use crate::mixer::{Mixer, Scene, Unreadable, check_recordings};
use crate::painter::{Painter, graphics};
use audio::{LoudnessMeter, amplify, frames, gain_for};
use domain::{CancelFlag, ExportRequest, MediaError, VideoExporter};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use render::{Nv12Frame, headless_gpu};
use std::sync::mpsc::sync_channel;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

const QUEUED_FRAMES: usize = 4;
const TURN_CHECK: Duration = Duration::from_millis(20);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn turn(cancel: &CancelFlag) -> Result<MutexGuard<'static, ()>, MediaError> {
    loop {
        match ONE_AT_A_TIME.try_lock() {
            Ok(turn) => return Ok(turn),
            Err(TryLockError::Poisoned(error)) => return Ok(error.into_inner()),
            Err(TryLockError::WouldBlock) if cancel.is_cancelled() => {
                return Err(MediaError::Cancelled);
            }
            Err(TryLockError::WouldBlock) => std::thread::sleep(TURN_CHECK),
        }
    }
}

struct Soundtrack<'a> {
    mixer: Mixer<'a>,
    gain: Option<f32>,
    written: usize,
}

impl<'a> Soundtrack<'a> {
    fn new(scene: Scene<'a>, gain: Option<f32>) -> Self {
        Self {
            mixer: Mixer::starting(scene, 0),
            gain,
            written: 0,
        }
    }

    fn next_block(&mut self, length: usize) -> Result<Option<Vec<[f32; 2]>>, MediaError> {
        let Some(mut block) = self.mixer.next_block()? else {
            return Ok(None);
        };
        if let Some(gain) = self.gain {
            amplify(&mut block, gain);
        }
        block.truncate(length.saturating_sub(self.written));
        self.written += block.len();
        Ok(Some(block))
    }
}

fn level(scene: Scene<'_>, gain: Option<f32>) -> Result<Option<f64>, MediaError> {
    let mut sound = Soundtrack::new(scene, gain);
    let mut meter = LoudnessMeter::default();
    while let Some(block) = sound.next_block(usize::MAX)? {
        meter.add(&block);
    }
    Ok(meter.level())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GpuExporter;

impl VideoExporter for GpuExporter {
    fn export(
        &self,
        request: &ExportRequest,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        let _turn = turn(cancel)?;
        let started = Instant::now();
        let canvas = *request.timeline.canvas();
        let rate = canvas.frame_rate;
        let total = rate.nearest_frame(request.timeline.duration()).max(1);
        let scene = Scene {
            timeline: &request.timeline,
            assets: &request.assets,
            unreadable: Unreadable::Fail,
            cancel,
        };
        check_recordings(scene)?;
        let target = request.loudness;
        let gain = target.map(|target| gain_for(target, |gain| level(scene, gain)));
        let gain = gain.transpose()?.flatten();
        let measured = started.elapsed();
        let mut writer = Mp4Writer::create(
            &request.output,
            VideoFormat {
                width: canvas.width,
                height: canvas.height,
                frame_rate: rate,
            },
        )?;
        let gpu = headless_gpu().map_err(graphics)?;
        let mut painter = Painter::new(gpu, (canvas.width, canvas.height));
        std::thread::scope(|scope| {
            let (sender, receiver) = sync_channel::<Nv12Frame>(QUEUED_FRAMES);
            let encoding = scope.spawn(move || {
                let mut sound = Soundtrack::new(scene, gain);
                let length = frames(rate.time_of_frame(total));
                for (frame, index) in receiver.iter().zip(1..) {
                    writer.write_video(&Nv12 {
                        luma: &frame.luma,
                        chroma: &frame.chroma,
                        stride: frame.stride,
                    })?;
                    while sound.written < frames(rate.time_of_frame(index))
                        && let Some(block) = sound.next_block(length)?
                    {
                        writer.write_audio(&block)?;
                    }
                }
                Ok(writer)
            });
            let mut outcome = Ok(());
            for index in 0..total {
                if cancel.is_cancelled() {
                    outcome = Err(MediaError::Cancelled);
                    break;
                }
                let frame = match painter.render(
                    &request.timeline,
                    &request.assets,
                    rate.time_of_frame(index),
                ) {
                    Ok(frame) => frame,
                    Err(error) => {
                        outcome = Err(error);
                        break;
                    }
                };
                if sender.send(frame).is_err() {
                    break;
                }
                progress(share(index, total));
            }
            drop(sender);
            let writer = encoding.join().unwrap_or_else(|_| {
                Err(MediaError::Failed {
                    context: "encode the video".into(),
                    source: "the encoding thread stopped unexpectedly".into(),
                })
            });
            outcome?;
            let writer = writer?;
            let encoder = writer.encoder_name();
            writer.finish()?;
            tracing::info!(encoder, total, ?measured, elapsed = ?started.elapsed(), "video exported");
            Ok(())
        })
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "progress needs no more than f32 precision"
)]
fn share(done: i64, total: i64) -> f32 {
    done as f32 / total as f32
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
pub(crate) mod common;

#[cfg(test)]
mod tests {
    use super::common::{flashing_source, ms, request};
    use super::*;
    use media_io::VideoReader;

    const STEP: usize = 24;

    fn sampled(luma: &[u8], stride: usize, size: (u32, u32)) -> Vec<i32> {
        (0..size.1 as usize)
            .step_by(STEP)
            .flat_map(|row| (0..size.0 as usize).step_by(STEP).map(move |x| (row, x)))
            .map(|(row, x)| i32::from(luma[row * stride + x]))
            .collect()
    }

    #[test]
    fn the_exported_frames_match_the_preview() {
        let folder = tempfile::TempDir::new().unwrap();
        let source = flashing_source(folder.path(), 4);
        let request = request(
            &source,
            folder.path().join("out.mp4"),
            &[(2000, 3500), (0, 1200)],
        );
        GpuExporter
            .export(&request, &CancelFlag::default(), &|_| {})
            .unwrap();
        let canvas = *request.timeline.canvas();
        let size = (canvas.width, canvas.height);
        let mut painter = Painter::new(headless_gpu().unwrap(), size);
        let mut exported = VideoReader::open(&request.output).unwrap();
        for index in 0..canvas.frame_rate.nearest_frame(ms(2700)) {
            let time = canvas.frame_rate.time_of_frame(index);
            let shown = painter
                .render(&request.timeline, &request.assets, time)
                .unwrap();
            let shown = sampled(&shown.luma, shown.stride, size);
            let picture = exported.next_picture().unwrap().unwrap();
            let written = sampled(picture.plane(0), picture.stride(0), size);
            let worst = shown.iter().zip(&written).map(|(a, b)| (a - b).abs()).max();
            assert!(worst <= Some(12), "frame {index} differs by {worst:?}");
        }
    }
}
