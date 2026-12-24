use audio::{audible_clips, frames, limit, mix_clip};
use domain::{Asset, AssetId, CancelFlag, Content, MediaError, TimeCode, Timeline};
use media_io::{AudioFormat, read_audio};
use std::collections::HashMap;
use std::sync::Arc;

const FORMAT: AudioFormat = AudioFormat {
    sample_rate: audio::SAMPLE_RATE,
    channels: 2,
};

type Piece = (AssetId, TimeCode, TimeCode);

#[derive(Default)]
pub(crate) struct Mixer {
    decoded: HashMap<Piece, Arc<Vec<f32>>>,
}

impl Mixer {
    pub(crate) fn mix(
        &mut self,
        timeline: &Timeline,
        assets: &HashMap<AssetId, Asset>,
        cancel: &CancelFlag,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let mut output = vec![[0.0; 2]; frames(timeline.duration())];
        let mut used = HashMap::new();
        for clip in audible_clips(timeline) {
            let (Content::Asset { asset_id, .. }, Some(range)) =
                (&clip.content, clip.source_range())
            else {
                continue;
            };
            let Some(asset) = assets.get(asset_id) else {
                continue;
            };
            let piece = (*asset_id, range.start(), range.end());
            let samples = match self.decoded.get(&piece).or_else(|| used.get(&piece)) {
                Some(samples) => Arc::clone(samples),
                None => Arc::new(read_audio(&asset.path, Some(range), FORMAT, cancel)?),
            };
            mix_clip(clip, samples.as_chunks::<2>().0, &mut output);
            used.insert(piece, samples);
        }
        self.decoded = used;
        limit(&mut output);
        Ok(output)
    }
}
