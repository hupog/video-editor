use audio::{Ducking, audible_clips, clean_voice, frames, limit, mix_clip};
use domain::{
    Asset, AssetId, CancelFlag, Clip, Content, MediaError, TimeCode, TimeRange, Timeline,
};
use media_io::{AudioFormat, read_audio};
use std::collections::HashMap;
use std::sync::Arc;

const FORMAT: AudioFormat = AudioFormat {
    sample_rate: audio::SAMPLE_RATE,
    channels: 2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unreadable {
    Fail,
    Silence,
}

#[derive(Clone)]
struct Piece {
    asset: AssetId,
    clean: bool,
    range: TimeRange,
    samples: Arc<Vec<f32>>,
}

impl Piece {
    fn covers(&self, asset: AssetId, clean: bool, range: TimeRange) -> bool {
        self.asset == asset
            && self.clean == clean
            && self.range.start() <= range.start()
            && range.end() <= self.range.end()
    }

    fn from(&self, start: TimeCode) -> &[[f32; 2]] {
        let samples = self.samples.as_chunks::<2>().0;
        let skipped = frames(start - self.range.start());
        samples.get(skipped..).unwrap_or_default()
    }
}

fn silence(length: usize) -> Result<Vec<[f32; 2]>, MediaError> {
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(length)
        .map_err(|error| MediaError::Failed {
            context: "hold the sound in memory".into(),
            source: Box::new(error),
        })?;
    samples.resize(length, [0.0; 2]);
    Ok(samples)
}

#[derive(Default)]
pub(crate) struct Mixer {
    decoded: Vec<Piece>,
}

impl Mixer {
    pub(crate) fn mix(
        &mut self,
        timeline: &Timeline,
        assets: &HashMap<AssetId, Asset>,
        unreadable: Unreadable,
        cancel: &CancelFlag,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let mut output = silence(frames(timeline.duration()))?;
        let mut used: Vec<Piece> = Vec::new();
        let (lowered, voices): (Vec<_>, Vec<_>) =
            audible_clips(timeline).partition(|(clip, _)| clip.sound.duck_db > 0.0);
        for (clip, level) in voices {
            if let Some((piece, start)) = self.piece(clip, assets, &used, unreadable, cancel)? {
                mix_clip((clip, level), piece.from(start), None, &mut output);
                used.push(piece);
            }
        }
        let ducking = (!lowered.is_empty()).then(|| Ducking::under(&output));
        for (clip, level) in lowered {
            if let Some((piece, start)) = self.piece(clip, assets, &used, unreadable, cancel)? {
                mix_clip(
                    (clip, level),
                    piece.from(start),
                    ducking.as_ref(),
                    &mut output,
                );
                used.push(piece);
            }
        }
        self.decoded = used;
        limit(&mut output);
        Ok(output)
    }

    fn piece(
        &self,
        clip: &Clip,
        assets: &HashMap<AssetId, Asset>,
        used: &[Piece],
        unreadable: Unreadable,
        cancel: &CancelFlag,
    ) -> Result<Option<(Piece, TimeCode)>, MediaError> {
        let (Content::Asset { asset_id, .. }, Some(range)) = (&clip.content, clip.source_range())
        else {
            return Ok(None);
        };
        let Some(asset) = assets.get(asset_id) else {
            return Ok(None);
        };
        let clean = clip.sound.clean_voice;
        let known = used
            .iter()
            .chain(&self.decoded)
            .find(|piece| piece.covers(*asset_id, clean, range));
        if let Some(piece) = known {
            return Ok(Some((piece.clone(), range.start())));
        }
        match read_audio(&asset.path, Some(range), FORMAT, cancel) {
            Ok(mut samples) => {
                if clean {
                    clean_voice(&mut samples, FORMAT.channels);
                }
                let piece = Piece {
                    asset: *asset_id,
                    clean,
                    range,
                    samples: Arc::new(samples),
                };
                Ok(Some((piece, range.start())))
            }
            Err(error) if unreadable == Unreadable::Silence => {
                tracing::warn!(%error, "a clip will be silent");
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{
        Canvas, ClipId, EditCommand, MediaInfo, MediaKind, Placement, SequenceId, Speed, TrackId,
        TrackKind, apply,
    };

    #[test]
    fn a_sound_that_does_not_fit_in_memory_is_an_error() {
        assert_eq!(silence(3).unwrap().len(), 3);
        assert!(silence(usize::MAX / 32).is_err());
    }

    #[test]
    fn a_missing_file_is_silent_in_the_preview_and_an_error_in_the_export() {
        let id = AssetId::generate();
        let second = TimeCode::from_millis(1000);
        let asset = Asset {
            id,
            path: "missing.mp4".into(),
            content_hash: String::new(),
            info: MediaInfo {
                kind: MediaKind::Audio,
                duration: Some(second),
                width: 0,
                height: 0,
                has_audio: true,
                frame_rate: None,
                is_hdr: false,
                rotation_degrees: 0,
            },
        };
        let track = TrackId::generate();
        let content = Content::Asset {
            asset_id: id,
            source_start: TimeCode::ZERO,
            speed: Speed::NORMAL,
        };
        let commands = [
            EditCommand::AddTrack {
                id: track,
                kind: TrackKind::Audio,
                name: "A1".into(),
                index: 0,
            },
            EditCommand::AddClips {
                clips: vec![(
                    track,
                    Clip::new(ClipId::generate(), TimeCode::ZERO, second, content),
                )],
                placement: Placement::Strict,
            },
        ];
        let base = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
        let facts = HashMap::from([(id, asset.facts())]);
        let timeline = apply(&base, &commands, &facts).unwrap();
        let assets = HashMap::from([(id, asset)]);
        let cancel = CancelFlag::default();
        let mix = |unreadable| Mixer::default().mix(&timeline, &assets, unreadable, &cancel);
        assert_eq!(mix(Unreadable::Silence).unwrap().len(), 48_000);
        assert!(mix(Unreadable::Fail).is_err());
    }
}
