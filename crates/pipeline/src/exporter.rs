use crate::mixer::{Mixer, Scene, Unreadable, check_recordings};
use crate::painter::{Painter, graphics};
use audio::{LoudnessMeter, amplify, frames, gain_for};
use domain::{CancelFlag, ExportRequest, MediaError, TimeCode, VideoExporter};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use render::{Nv12Frame, RenderError, headless_gpu};
use std::path::{Path, PathBuf};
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

fn is_lost(error: &MediaError) -> bool {
    matches!(error, MediaError::Failed { source, .. } if source.is::<RenderError>())
}

fn draw(
    painter: &mut Painter,
    request: &ExportRequest,
    time: TimeCode,
    fonts: &Path,
) -> Result<Nv12Frame, MediaError> {
    let drawn = painter.render(&request.timeline, &request.assets, time);
    match drawn {
        Err(error) if is_lost(&error) => {
            tracing::warn!("the graphics card was lost and is opened again");
            let gpu = headless_gpu().map_err(graphics)?;
            *painter = Painter::new(gpu, painter.size(), fonts);
            painter.render(&request.timeline, &request.assets, time)
        }
        drawn => drawn,
    }
}

#[derive(Clone, Debug, Default)]
pub struct GpuExporter {
    fonts: PathBuf,
}

impl GpuExporter {
    pub const fn new(fonts: PathBuf) -> Self {
        Self { fonts }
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
            metered: false,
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
                encoding: request.encoding,
            },
        )?;
        let gpu = headless_gpu().map_err(graphics)?;
        let mut painter = Painter::new(gpu, (canvas.width, canvas.height), &self.fonts);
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
                let time = rate.time_of_frame(index);
                let frame = match draw(&mut painter, request, time, &self.fonts) {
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
    use domain::{BlendMode, EditCommand, Effect, EffectKind, apply};
    use media_io::VideoReader;
    use render::software_gpu;
    use std::sync::Arc;

    const STEP: usize = 24;

    fn sampled(luma: &[u8], stride: usize, size: (u32, u32)) -> Vec<i32> {
        (0..size.1 as usize)
            .step_by(STEP)
            .flat_map(|row| (0..size.0 as usize).step_by(STEP).map(move |x| (row, x)))
            .map(|(row, x)| i32::from(luma[row * stride + x]))
            .collect()
    }

    #[test]
    fn a_lost_graphics_card_does_not_stop_the_export() {
        let folder = tempfile::TempDir::new().unwrap();
        let source = flashing_source(folder.path(), 2);
        let mut request = request(&source, folder.path().join("out.mp4"), &[(0, 1000)]);
        let clip = request.timeline.tracks()[0].clips[0].id;
        let effects = [EffectKind::Glow, EffectKind::Mirror].map(Effect::new);
        let commands = [
            EditCommand::SetEffects {
                clip,
                effects: effects.into(),
            },
            EditCommand::SetBlend {
                clip,
                blend: BlendMode::Screen,
            },
        ];
        let assets = request.assets.values();
        let catalog = assets.map(|asset| (asset.id, asset.facts())).collect();
        let changed = apply(&request.timeline, &commands, &catalog).unwrap();
        request.timeline = Arc::new(changed);
        let canvas = *request.timeline.canvas();
        let gpu = headless_gpu().unwrap();
        let device = gpu.device.clone();
        let mut painter = Painter::new(gpu, (canvas.width, canvas.height), folder.path());
        let before = draw(&mut painter, &request, ms(500), folder.path()).unwrap();
        device.destroy();
        let after = draw(&mut painter, &request, ms(500), folder.path()).unwrap();
        assert!(before.luma == after.luma);
    }

    #[test]
    fn the_system_renderer_draws_the_same_picture() {
        let folder = tempfile::TempDir::new().unwrap();
        let source = flashing_source(folder.path(), 2);
        let request = request(&source, folder.path().join("out.mp4"), &[(0, 1000)]);
        let canvas = *request.timeline.canvas();
        let size = (canvas.width, canvas.height);
        let [card, processor] = [headless_gpu(), software_gpu()].map(|gpu| {
            let mut painter = Painter::new(gpu.unwrap(), size, folder.path());
            let frame = draw(&mut painter, &request, ms(500), folder.path()).unwrap();
            sampled(&frame.luma, frame.stride, size)
        });
        let worst = card
            .iter()
            .zip(&processor)
            .map(|(a, b)| (a - b).abs())
            .max();
        assert!(worst <= Some(3), "they differ by {worst:?}");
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
        GpuExporter::default()
            .export(&request, &CancelFlag::default(), &|_| {})
            .unwrap();
        let canvas = *request.timeline.canvas();
        let size = (canvas.width, canvas.height);
        let mut painter = Painter::new(headless_gpu().unwrap(), size, folder.path());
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
