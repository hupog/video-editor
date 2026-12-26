use crate::mixer::{Mixer, Unreadable};
use crate::painter::{Painter, graphics};
use audio::{frames, normalize};
use domain::{
    CancelFlag, Container, ExportRequest, MediaError, TimeCode, VideoCodec, VideoExporter,
};
use media_io::{Mp4Writer, Nv12, PictureWriter, Pixels, VideoFormat, pixels, working_codecs};
use render::{Master, MasterFrame, MasterKind, Nv12Frame, RenderError, headless_gpu};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::sync_channel;
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};
use video_surface::GpuHandle;

const QUEUED_FRAMES: usize = 4;
const SOUND_BLOCK: usize = 48_000;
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

struct Artist<'a> {
    request: &'a ExportRequest,
    fonts: &'a Path,
    painter: Painter,
    master: Option<Master>,
}

enum Drawn {
    Nv12(Nv12Frame),
    Master(MasterFrame),
}

fn master(gpu: &GpuHandle, size: (u32, u32), kind: Pixels) -> Result<Option<Master>, MediaError> {
    let kind = match kind {
        Pixels::Nv12 => return Ok(None),
        Pixels::TenBitSignal => MasterKind::TenBitSignal,
        Pixels::Colors => MasterKind::Colors,
    };
    let master = Master::new(gpu.clone(), size, kind);
    master.map(Some).map_err(graphics)
}

impl<'a> Artist<'a> {
    fn new(request: &'a ExportRequest, fonts: &'a Path) -> Result<Self, MediaError> {
        let gpu = headless_gpu().map_err(graphics)?;
        let canvas = request.timeline.canvas();
        let size = (canvas.width, canvas.height);
        Ok(Self {
            request,
            fonts,
            master: master(&gpu, size, pixels(&request.encoding))?,
            painter: Painter::new(gpu, size, fonts),
        })
    }

    fn draw(&mut self, time: TimeCode) -> Result<Drawn, MediaError> {
        if self.master.is_none() {
            return draw(&mut self.painter, self.request, time, self.fonts).map(Drawn::Nv12);
        }
        match self.draw_master(time) {
            Err(error) if is_lost(&error) => {
                tracing::warn!("the graphics card was lost and is opened again");
                *self = Self::new(self.request, self.fonts)?;
                self.draw_master(time)
            }
            drawn => drawn,
        }
    }

    fn draw_master(&mut self, time: TimeCode) -> Result<Drawn, MediaError> {
        let request = self.request;
        self.painter
            .compose(&request.timeline, &request.assets, time)?;
        let composed = self.painter.surface(0).view;
        let master = self.master.as_ref();
        let read = master.map(|master| master.read(&composed));
        read.unwrap_or(Err(RenderError::TooLarge))
            .map(Drawn::Master)
            .map_err(graphics)
    }
}

enum Sink {
    Film(Box<Mp4Writer>),
    Pictures(Box<PictureWriter>),
}

impl Sink {
    fn create(request: &ExportRequest) -> Result<Self, MediaError> {
        let canvas = request.timeline.canvas();
        let size = (canvas.width, canvas.height);
        let output = &request.output;
        Ok(match request.encoding.container {
            Container::Images => Self::Pictures(PictureWriter::folder(output, size)?.into()),
            Container::Image => Self::Pictures(PictureWriter::single(output, size)?.into()),
            _ => {
                let format = VideoFormat {
                    width: canvas.width,
                    height: canvas.height,
                    frame_rate: canvas.frame_rate,
                    encoding: request.encoding,
                };
                Self::Film(Mp4Writer::create(output, format)?.into())
            }
        })
    }

    fn picture(&mut self, drawn: &Drawn) -> Result<(), MediaError> {
        match (self, drawn) {
            (Self::Film(film), Drawn::Nv12(frame)) => film.write_video(&Nv12 {
                luma: &frame.luma,
                chroma: &frame.chroma,
                stride: frame.stride,
            }),
            (Self::Film(film), Drawn::Master(frame)) => film.write_master(&frame.pixels),
            (Self::Pictures(pictures), Drawn::Master(frame)) => pictures.write(&frame.pixels),
            (Self::Pictures(_), Drawn::Nv12(_)) => Ok(()),
        }
    }

    fn sound(&mut self, samples: &[[f32; 2]]) -> Result<(), MediaError> {
        match self {
            Self::Film(film) => film.write_audio(samples),
            Self::Pictures(_) => Ok(()),
        }
    }

    fn finish(self) -> Result<(), MediaError> {
        match self {
            Self::Film(film) => {
                tracing::info!(encoder = film.encoder_name(), "file written");
                film.finish()
            }
            Self::Pictures(pictures) => pictures.finish(),
        }
    }
}

fn frames_of(request: &ExportRequest) -> Range<i64> {
    let rate = request.timeline.canvas().frame_rate;
    let last = rate.nearest_frame(request.timeline.duration()).max(1);
    request.range.map_or(0..last, |range| {
        let first = rate.nearest_frame(range.start()).clamp(0, last - 1);
        first..rate.nearest_frame(range.end()).clamp(first + 1, last)
    })
}

fn sound_of(
    request: &ExportRequest,
    shown: &Range<i64>,
    cancel: &CancelFlag,
) -> Result<Vec<[f32; 2]>, MediaError> {
    if !request.encoding.container.has_sound() {
        return Ok(Vec::new());
    }
    let mut sound =
        Mixer::default().mix(&request.timeline, &request.assets, Unreadable::Fail, cancel)?;
    if request.range.is_some() {
        let rate = request.timeline.canvas().frame_rate;
        sound.truncate(frames(rate.time_of_frame(shown.end)));
        let before = frames(rate.time_of_frame(shown.start)).min(sound.len());
        sound.drain(..before);
    }
    if let Some(target) = request.loudness {
        normalize(&mut sound, target);
    }
    Ok(sound)
}

fn write_sound(
    request: &ExportRequest,
    sound: &[[f32; 2]],
    cancel: &CancelFlag,
    progress: &dyn Fn(f32),
) -> Result<(), MediaError> {
    let mut sink = Sink::create(request)?;
    let total = i64::try_from(sound.len()).unwrap_or(i64::MAX).max(1);
    for (block, done) in sound.chunks(SOUND_BLOCK).zip((0..).step_by(SOUND_BLOCK)) {
        if cancel.is_cancelled() {
            return Err(MediaError::Cancelled);
        }
        sink.sound(block)?;
        progress(share(done, total));
    }
    sink.finish()
}

impl VideoExporter for GpuExporter {
    fn codecs(&self) -> Vec<VideoCodec> {
        static WORKING: OnceLock<Vec<VideoCodec>> = OnceLock::new();
        WORKING.get_or_init(working_codecs).clone()
    }

    fn export(
        &self,
        request: &ExportRequest,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        let _turn = turn(cancel)?;
        let started = Instant::now();
        let rate = request.timeline.canvas().frame_rate;
        let shown = frames_of(request);
        let total = shown.end - shown.start;
        let sound = sound_of(request, &shown, cancel)?;
        let mixed = started.elapsed();
        if !request.encoding.container.has_picture() {
            return write_sound(request, &sound, cancel, progress);
        }
        let mut sink = Sink::create(request)?;
        let mut artist = Artist::new(request, &self.fonts)?;
        std::thread::scope(|scope| {
            let (sender, receiver) = sync_channel::<Drawn>(QUEUED_FRAMES);
            let first = frames(rate.time_of_frame(shown.start));
            let encoding = scope.spawn(move || {
                let mut written = 0;
                for (frame, index) in receiver.iter().zip(shown.start + 1..) {
                    sink.picture(&frame)?;
                    let until = frames(rate.time_of_frame(index)) - first;
                    let until = until.min(sound.len());
                    sink.sound(&sound[written.min(until)..until])?;
                    written = until;
                }
                Ok(sink)
            });
            let mut outcome = Ok(());
            for index in 0..total {
                if cancel.is_cancelled() {
                    outcome = Err(MediaError::Cancelled);
                    break;
                }
                let frame = match artist.draw(rate.time_of_frame(shown.start + index)) {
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
            let sink = encoding.join().unwrap_or_else(|_| {
                Err(MediaError::Failed {
                    context: "encode the video".into(),
                    source: "the encoding thread stopped unexpectedly".into(),
                })
            });
            outcome?;
            sink?.finish()?;
            tracing::info!(total, ?mixed, elapsed = ?started.elapsed(), "video exported");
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
    use render::software_gpu;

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
        let request = request(&source, folder.path().join("out.mp4"), &[(0, 1000)]);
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
