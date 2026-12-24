use crate::mixer::{Mixer, Unreadable};
use crate::painter::{Painter, graphics};
use audio::frames;
use domain::{CancelFlag, ExportRequest, MediaError, VideoExporter};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use render::{Nv12Frame, headless_gpu};
use std::sync::mpsc::sync_channel;
use std::time::Instant;

const QUEUED_FRAMES: usize = 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct GpuExporter;

impl VideoExporter for GpuExporter {
    fn export(
        &self,
        request: &ExportRequest,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        let started = Instant::now();
        let canvas = *request.timeline.canvas();
        let rate = canvas.frame_rate;
        let total = rate.nearest_frame(request.timeline.duration()).max(1);
        let sound =
            Mixer::default().mix(&request.timeline, &request.assets, Unreadable::Fail, cancel)?;
        let mixed = started.elapsed();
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
                let mut written = 0;
                for (frame, index) in receiver.iter().zip(1..) {
                    writer.write_video(&Nv12 {
                        luma: &frame.luma,
                        chroma: &frame.chroma,
                        stride: frame.stride,
                    })?;
                    let until = frames(rate.time_of_frame(index)).min(sound.len());
                    writer.write_audio(&sound[written.min(until)..until])?;
                    written = until;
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
            tracing::info!(encoder, total, ?mixed, elapsed = ?started.elapsed(), "video exported");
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
