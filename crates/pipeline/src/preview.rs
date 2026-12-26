use domain::{Asset, CancelFlag, MediaError, MediaKind, MediaPreview, Thumbnail, TimeCode};
use media_io::{AudioFormat, VideoReader, read_audio};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

const PEAKS_PER_SECOND: u32 = 50;
const FORMAT: AudioFormat = AudioFormat {
    sample_rate: 8000,
    channels: 1,
};
const HEIGHT: u32 = 72;
const KEPT_OPEN: usize = 2;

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
        VideoReader::open(path)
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
