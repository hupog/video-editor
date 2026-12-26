use audio::{Ducking, Heard, clean_voice, frames, heard_clips, limit, mix_clip};
use domain::{
    Asset, AssetId, CancelFlag, Content, MediaError, Sequence, SequenceId, TimeCode, TimeRange,
    Timeline, Track,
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
        let mut mixing = Mixing {
            timeline,
            assets,
            unreadable,
            cancel,
            decoded: &self.decoded,
            used: Vec::new(),
            mixed: HashMap::new(),
        };
        let mut output = mixing.layered(timeline.tracks(), timeline.duration(), false)?;
        self.decoded = mixing.used;
        limit(&mut output);
        Ok(output)
    }
}

struct Mixing<'a> {
    timeline: &'a Timeline,
    assets: &'a HashMap<AssetId, Asset>,
    unreadable: Unreadable,
    cancel: &'a CancelFlag,
    decoded: &'a [Piece],
    used: Vec<Piece>,
    mixed: HashMap<(SequenceId, bool), Arc<Vec<[f32; 2]>>>,
}

impl<'a> Mixing<'a> {
    fn layered(
        &mut self,
        tracks: &'a [Track],
        length: TimeCode,
        clean: bool,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let mut output = silence(frames(length))?;
        let (lowered, voices): (Vec<_>, Vec<_>) = heard_clips(self.timeline, tracks)
            .into_iter()
            .partition(|heard| heard.clip.sound.duck_db > 0.0);
        for heard in voices {
            self.add(&heard, clean, None, &mut output)?;
        }
        let ducking = (!lowered.is_empty()).then(|| Ducking::under(&output));
        for heard in lowered {
            self.add(&heard, clean, ducking.as_ref(), &mut output)?;
        }
        Ok(output)
    }

    fn add(
        &mut self,
        heard: &Heard<'a>,
        clean: bool,
        ducking: Option<&Ducking>,
        output: &mut [[f32; 2]],
    ) -> Result<(), MediaError> {
        let Some(range) = heard.clip.source_range() else {
            return Ok(());
        };
        let clean = clean || heard.clean_voice;
        match heard.clip.content {
            Content::Asset { asset_id, .. } => {
                if let Some(piece) = self.piece(asset_id, clean, range)? {
                    mix_clip(heard, piece.from(range.start()), ducking, output);
                    self.used.push(piece);
                }
            }
            Content::Nested { sequence, .. } => {
                if let Some(sequence) = self.timeline.sequence(sequence) {
                    let samples = self.nested(sequence, range, clean)?;
                    mix_clip(heard, &samples, ducking, output);
                }
            }
            Content::Title { .. }
            | Content::Adjustment
            | Content::Caption { .. }
            | Content::Shape { .. } => {}
        }
        Ok(())
    }

    fn nested(
        &mut self,
        sequence: &'a Sequence,
        range: TimeRange,
        clean: bool,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let key = (sequence.id(), clean);
        let known = self.mixed.get(&key).cloned();
        let whole = if let Some(known) = known {
            known
        } else {
            let mixed = self.layered(sequence.tracks(), sequence.duration(), clean)?;
            Arc::clone(self.mixed.entry(key).insert_entry(Arc::new(mixed)).get())
        };
        let (start, end) = (frames(range.start()), frames(range.end()));
        let mut samples = whole[start.min(whole.len())..end.min(whole.len())].to_vec();
        samples.extend(silence(end - start - samples.len())?);
        Ok(samples)
    }

    fn piece(
        &self,
        asset_id: AssetId,
        clean: bool,
        range: TimeRange,
    ) -> Result<Option<Piece>, MediaError> {
        let Some(asset) = self.assets.get(&asset_id) else {
            return Ok(None);
        };
        let known = self
            .used
            .iter()
            .chain(self.decoded)
            .find(|piece| piece.covers(asset_id, clean, range));
        if let Some(piece) = known {
            return Ok(Some(piece.clone()));
        }
        match read_audio(&asset.path, Some(range), FORMAT, self.cancel) {
            Ok(mut samples) => {
                if clean {
                    clean_voice(&mut samples, FORMAT.channels);
                }
                Ok(Some(Piece {
                    asset: asset_id,
                    clean,
                    range,
                    samples: Arc::new(samples),
                }))
            }
            Err(error) if self.unreadable == Unreadable::Silence => {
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
        Canvas, Clip, ClipId, EditCommand, MediaInfo, MediaKind, Placement, SequenceId, Speed,
        TrackId, TrackKind, apply,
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
