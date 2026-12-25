use domain::{
    CancelFlag, MediaError, TimeCode, TimeRange, Transcript, TranscriptSegment, TranscriptWord,
};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use whisper_rs::{
    DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext,
    WhisperContextParameters, WhisperError, WhisperSegment,
};

pub struct Transcriber {
    context: Mutex<WhisperContext>,
}

fn failed(context: &'static str) -> impl Fn(WhisperError) -> MediaError {
    move |error| MediaError::Failed {
        context: context.into(),
        source: Box::new(error),
    }
}

fn preset(model: &Path) -> Option<DtwModelPreset> {
    let name = model.file_name()?.to_string_lossy().to_lowercase();
    let presets = [
        ("large-v3-turbo", DtwModelPreset::LargeV3Turbo),
        ("large-v3", DtwModelPreset::LargeV3),
        ("large-v2", DtwModelPreset::LargeV2),
        ("large-v1", DtwModelPreset::LargeV1),
        ("medium.en", DtwModelPreset::MediumEn),
        ("medium", DtwModelPreset::Medium),
        ("small.en", DtwModelPreset::SmallEn),
        ("small", DtwModelPreset::Small),
        ("base.en", DtwModelPreset::BaseEn),
        ("base", DtwModelPreset::Base),
        ("tiny.en", DtwModelPreset::TinyEn),
        ("tiny", DtwModelPreset::Tiny),
    ];
    presets
        .into_iter()
        .find(|(known, _)| name.contains(known))
        .map(|(_, preset)| preset)
}

impl Transcriber {
    pub fn load(model: &Path) -> Result<Self, MediaError> {
        whisper_rs::install_logging_hooks();
        let mut parameters = WhisperContextParameters::default();
        if let Some(model_preset) = preset(model) {
            parameters.dtw_parameters(DtwParameters {
                mode: DtwMode::ModelPreset { model_preset },
                ..DtwParameters::default()
            });
        }
        let context = WhisperContext::new_with_params(model, parameters)
            .map_err(failed("load the speech model"))?;
        Ok(Self {
            context: Mutex::new(context),
        })
    }

    pub fn transcribe(
        &self,
        samples: &[f32],
        cancel: &CancelFlag,
        progress: impl FnMut(f32) + 'static,
    ) -> Result<Transcript, MediaError> {
        let context = self.context.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = context
            .create_state()
            .map_err(failed("prepare the speech model"))?;
        let mut parameters = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        parameters.set_language(Some("auto"));
        parameters.set_token_timestamps(true);
        parameters.set_print_progress(false);
        parameters.set_print_realtime(false);
        parameters.set_print_special(false);
        parameters.set_print_timestamps(false);
        parameters.set_suppress_nst(true);
        let mut progress = progress;
        parameters.set_progress_callback_safe(move |percent: i32| {
            progress(f32::from(i16::try_from(percent).unwrap_or(100)) / 100.0);
        });
        let stop = cancel.clone();
        let boxed_for_the_binding: Box<dyn FnMut() -> bool> = Box::new(move || stop.is_cancelled());
        parameters.set_abort_callback_safe(boxed_for_the_binding);
        let outcome = state.full(parameters, samples);
        if cancel.is_cancelled() {
            return Err(MediaError::Cancelled);
        }
        outcome.map_err(failed("transcribe the speech"))?;
        let language = whisper_rs::get_lang_str(state.full_lang_id_from_state())
            .unwrap_or_default()
            .to_owned();
        Ok(Transcript {
            language,
            segments: state.as_iter().filter_map(|part| segment(&part)).collect(),
        })
    }
}

fn hundredths(value: i64) -> TimeCode {
    TimeCode::from_millis(value.max(0) * 10)
}

struct Token {
    bytes: Vec<u8>,
    at: i64,
}

fn segment(part: &WhisperSegment<'_>) -> Option<TranscriptSegment> {
    let text = part.to_str_lossy().ok()?.trim().to_owned();
    let range = TimeRange::new(
        hundredths(part.start_timestamp()),
        hundredths(part.end_timestamp()),
    )
    .ok()?;
    let mut tokens = Vec::new();
    for index in 0..part.n_tokens() {
        let Some(token) = part.get_token(index) else {
            continue;
        };
        let bytes = token.to_bytes().unwrap_or_default();
        if bytes.starts_with(b"[_") || bytes.starts_with(b"<|") {
            continue;
        }
        let data = token.token_data();
        tokens.push(Token {
            bytes: bytes.to_vec(),
            at: if data.t_dtw >= 0 { data.t_dtw } else { data.t0 },
        });
    }
    (!text.is_empty()).then(|| TranscriptSegment {
        words: words(&tokens, part.end_timestamp()),
        text,
        range,
    })
}

fn words(tokens: &[Token], end: i64) -> Vec<TranscriptWord> {
    const LONGEST: i64 = 120;
    let mut groups: Vec<(Vec<u8>, i64, i64)> = Vec::new();
    for token in tokens {
        match groups.last_mut() {
            Some((bytes, _, last)) if !token.bytes.starts_with(b" ") => {
                bytes.extend(&token.bytes);
                *last = token.at;
            }
            _ => groups.push((token.bytes.clone(), token.at, token.at)),
        }
    }
    let starts: Vec<i64> = groups.iter().map(|(_, at, _)| *at).collect();
    groups
        .iter()
        .enumerate()
        .filter_map(|(index, (bytes, start, last))| {
            let next = starts.get(index + 1).copied().unwrap_or(end);
            let finish = next.min(last + LONGEST).max(start + 1);
            let text = String::from_utf8_lossy(bytes).trim().to_owned();
            let range = TimeRange::new(hundredths(*start), hundredths(finish)).ok()?;
            (!text.is_empty()).then_some(TranscriptWord { text, range })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(text: &str, at: i64) -> Token {
        Token {
            bytes: text.as_bytes().to_vec(),
            at,
        }
    }

    #[test]
    fn tokens_are_joined_into_words_with_their_own_times() {
        let tokens = [
            token(" Cada", 10),
            token(" cier", 40),
            token("re", 55),
            token(".", 60),
            token(" Fin", 300),
        ];
        let found: Vec<_> = words(&tokens, 340)
            .into_iter()
            .map(|word| {
                (
                    word.text,
                    word.range.start().as_millis(),
                    word.range.end().as_millis(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("Cada".to_owned(), 100, 400),
                ("cierre.".to_owned(), 400, 1800),
                ("Fin".to_owned(), 3000, 3400),
            ]
        );
    }
}
