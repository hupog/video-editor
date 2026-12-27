use crate::painter::{Painter, graphics};
use domain::{
    Asset, AssetId, CancelFlag, MediaError, MediaKind, MediaPreview, Thumbnail, TimeCode, Timeline,
};
use media_io::{AudioFormat, VideoReader, visit_audio};
use render::{Nv12Frame, headless_gpu};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use video_surface::GpuHandle;

const PEAKS_PER_SECOND: u32 = 50;
const FORMAT: AudioFormat = AudioFormat {
    sample_rate: 8000,
    channels: 1,
};
const HEIGHT: u32 = 72;
const KEPT_OPEN: usize = 4;
const THREADS: usize = 2;

static CARD: Mutex<Option<GpuHandle>> = Mutex::new(None);

struct Opened {
    path: PathBuf,
    at: TimeCode,
    reader: VideoReader,
}

#[derive(Default)]
pub struct Preview {
    opened: Mutex<Vec<Opened>>,
}

impl Preview {
    fn opened(&self) -> MutexGuard<'_, Vec<Opened>> {
        self.opened.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn reader(&self, path: &Path, at: TimeCode) -> Result<VideoReader, MediaError> {
        let mut opened = self.opened();
        let usable = opened
            .iter()
            .enumerate()
            .filter(|(_, own)| own.path == path && own.at <= at);
        let nearest = usable.max_by_key(|(_, own)| own.at).map(|(index, _)| index);
        if let Some(index) = nearest {
            return Ok(opened.remove(index).reader);
        }
        drop(opened);
        VideoReader::open_with_threads(path, THREADS)
    }

    fn keep(&self, path: &Path, at: TimeCode, reader: VideoReader) {
        let mut opened = self.opened();
        if opened.len() >= KEPT_OPEN {
            opened.remove(0);
        }
        opened.push(Opened {
            path: path.to_owned(),
            at,
            reader,
        });
    }
}

impl MediaPreview for Preview {
    fn thumbnail(&self, asset: &Asset, at: TimeCode) -> Result<Thumbnail, MediaError> {
        let at = if asset.info.kind == MediaKind::Image {
            TimeCode::ZERO
        } else {
            at
        };
        let mut reader = self.reader(&asset.path, at)?;
        let thumbnail = reader
            .thumbnail_at(at, HEIGHT)?
            .ok_or_else(|| MediaError::Unsupported(asset.path.display().to_string()))?;
        self.keep(&asset.path, at, reader);
        Ok(thumbnail)
    }

    fn close_thumbnails(&self) {
        self.opened().clear();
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
        let peaks = Preview::default()
            .waveform(asset, &CancelFlag::default())
            .unwrap();
        assert!((150..=152).contains(&peaks.len()), "{}", peaks.len());
        for second in [0, 50, 100] {
            assert!(peaks[second + 2] > 150 && peaks[second + 25] < 30);
        }
    }
}
