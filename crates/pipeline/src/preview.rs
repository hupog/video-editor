use domain::{Asset, CancelFlag, MediaError, MediaKind, MediaPreview, Thumbnail, TimeCode};
use media_io::{AudioFormat, thumbnail, visit_audio};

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
        let window = (FORMAT.sample_rate / PEAKS_PER_SECOND) as usize;
        let mut peaks = Vec::new();
        visit_audio(&asset.path, FORMAT, cancel, |at, sample| {
            let index = at / window;
            if peaks.len() <= index {
                peaks.resize(index + 1, 0.0_f32);
            }
            peaks[index] = peaks[index].max(sample[0].abs());
        })?;
        Ok(peaks.into_iter().map(peak).collect())
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the peak is limited to the range of a byte"
)]
fn peak(level: f32) -> u8 {
    (level.min(1.0).sqrt() * 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exporter::common::{flashing_source, request};

    #[test]
    fn the_waveform_shows_each_beep() {
        let folder = tempfile::TempDir::new().unwrap();
        let source = flashing_source(folder.path(), 3);
        let request = request(&source, "unused.mp4".into(), &[(0, 1000)]);
        let asset = request.assets.values().next().unwrap();
        let peaks = Preview.waveform(asset, &CancelFlag::default()).unwrap();
        assert!((150..=152).contains(&peaks.len()), "{}", peaks.len());
        for second in [0, 50, 100] {
            assert!(peaks[second + 2] > 150 && peaks[second + 25] < 30);
        }
    }
}
