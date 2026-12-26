use crate::painter::{Painter, graphics};
use domain::{
    Asset, AssetId, CancelFlag, MediaError, MediaKind, MediaPreview, Thumbnail, TimeCode, Timeline,
};
use media_io::{AudioFormat, thumbnail, visit_audio};
use render::{Nv12Frame, headless_gpu};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use video_surface::GpuHandle;

const PEAKS_PER_SECOND: u32 = 50;
const FORMAT: AudioFormat = AudioFormat {
    sample_rate: 8000,
    channels: 1,
};
const HEIGHT: u32 = 72;

static CARD: Mutex<Option<GpuHandle>> = Mutex::new(None);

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

    fn frame(
        &self,
        timeline: &Timeline,
        assets: &HashMap<AssetId, Asset>,
        at: TimeCode,
    ) -> Result<Thumbnail, MediaError> {
        let mut card = CARD.lock().unwrap_or_else(PoisonError::into_inner);
        let gpu = match card.take() {
            Some(gpu) => gpu,
            None => headless_gpu().map_err(graphics)?,
        };
        let size = (timeline.canvas().width, timeline.canvas().height);
        let mut painter = Painter::new(gpu.clone(), size, Path::new(""));
        let frame = painter.render(timeline, assets, at)?;
        *card = Some(gpu);
        Ok(colored(&frame, size))
    }
}

fn colored(frame: &Nv12Frame, (width, height): (u32, u32)) -> Thumbnail {
    let (across, down) = (width as usize, height as usize);
    let mut rgba = Vec::with_capacity(across * down * 4);
    for row in 0..down {
        let luma = &frame.luma[row * frame.stride..][..across];
        let chroma = &frame.chroma[row / 2 * frame.stride..][..across];
        for (column, level) in luma.iter().enumerate() {
            let light = (f32::from(*level) - 16.0) / 219.0;
            let part = |own: usize| (f32::from(chroma[column / 2 * 2 + own]) - 128.0) / 224.0;
            let (red, blue) = (light + part(1) * 1.5748, light + part(0) * 1.8556);
            let green = (light - 0.2126 * red - 0.0722 * blue) / 0.7152;
            rgba.extend([red, green, blue].map(byte));
            rgba.push(255);
        }
    }
    Thumbnail {
        width,
        height,
        rgba,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the level is limited to the range of a byte"
)]
fn byte(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 255.0).round() as u8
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
