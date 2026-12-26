use crate::analyzer::brightness;
use domain::{Asset, CameraMeter, CameraPath, CancelFlag, MAX_CAMERA_STEPS, MediaError, TimeRange};
use media_analysis::CameraTracker;
use media_io::VideoReader;
use std::time::Instant;

pub struct LocalCamera;

fn unusable(asset: &Asset) -> MediaError {
    MediaError::Unsupported(asset.path.display().to_string())
}

impl CameraMeter for LocalCamera {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "progress needs no more than f32 precision"
    )]
    fn camera_path(
        &self,
        asset: &Asset,
        range: TimeRange,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<CameraPath, MediaError> {
        let started = Instant::now();
        let mut reader = VideoReader::open(&asset.path)?;
        let rotation = reader.rotation();
        reader.picture_at(range.start())?;
        let first = reader.current().ok_or_else(|| unusable(asset))?;
        let (width, height) = (first.width(), first.height());
        let mut tracker = CameraTracker::new((width as usize, height as usize), rotation);
        let mut frames = 0;
        while let Some(picture) = reader.current().filter(|own| own.time < range.end()) {
            if cancel.is_cancelled() {
                return Err(MediaError::Cancelled);
            }
            if (picture.width(), picture.height()) != (width, height) || frames >= MAX_CAMERA_STEPS
            {
                return Err(unusable(asset));
            }
            let (light, stride) = brightness(picture);
            tracker.push(picture.time, &light, stride);
            frames += 1;
            let done = (picture.time - range.start()).as_seconds() / range.duration().as_seconds();
            progress(done.clamp(0.0, 1.0) as f32);
            reader.next_picture()?;
        }
        tracing::info!(frames, total = ?started.elapsed(), "camera movement measured");
        let upright = if rotation % 180 == 0 {
            (width, height)
        } else {
            (height, width)
        };
        CameraPath::new(asset.id, range, upright, &tracker.finish()).ok_or_else(|| unusable(asset))
    }
}
