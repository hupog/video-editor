use domain::{Asset, CancelFlag, MediaError, MediaKind, MediaPreview, Thumbnail, TimeCode};
use media_io::{AudioFormat, read_audio, thumbnail};

const PEAKS_PER_SECOND: u32 = 50;
const FORMAT: AudioFormat = AudioFormat {
    sample_rate: 8000,
    channels: 1,
};
const HEIGHT: u32 = 72;

#[derive(Clone, Copy, Debug, Default)]
pub struct Preview;

impl MediaPreview for Preview {
    fn thumbnail(&self, asset: &Asset, at: TimeCode) -> Result<Thumbnail, MediaError> {
        let at = if asset.info.kind == MediaKind::Image {
            TimeCode::ZERO
        } else {
            at
        };
        thumbnail(&asset.path, at, HEIGHT)
    }

    fn waveform(&self, asset: &Asset, cancel: &CancelFlag) -> Result<Vec<u8>, MediaError> {
        if !asset.info.has_audio {
            return Ok(Vec::new());
        }
        let samples = read_audio(&asset.path, None, FORMAT, cancel)?;
        Ok(samples
            .chunks((FORMAT.sample_rate / PEAKS_PER_SECOND) as usize)
            .map(peak)
            .collect())
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the peak is limited to the range of a byte"
)]
fn peak(window: &[f32]) -> u8 {
    let level = window
        .iter()
        .fold(0.0_f32, |peak, value| peak.max(value.abs()));
    (level.min(1.0).sqrt() * 255.0) as u8
}
