use audio::{audible_clips, frames, limit, mix_clip};
use domain::{
    AssetId, CancelFlag, ClipId, Content, ExportRequest, MediaError, MediaKind, TimeCode,
    VideoExporter,
};
use media_io::{
    AudioFormat, ColorMatrix, Depth, Mp4Writer, Nv12, Picture, Transfer, VideoFormat, VideoReader,
    read_audio,
};
use render::{
    Compositor, Drawing, Gpu, Layer, LayerSource, Matrix, Nv12Frame, Pixels, Planes, RenderError,
    SampleDepth, TextEngine, TextImage, TransferCurve, layers_at,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::Instant;

const TIMING_MARGIN: TimeCode = TimeCode::from_millis(1);
const QUEUED_FRAMES: usize = 4;
const MIX: AudioFormat = AudioFormat {
    sample_rate: audio::SAMPLE_RATE,
    channels: 2,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct GpuExporter;

fn graphics(error: RenderError) -> MediaError {
    MediaError::Failed {
        context: "draw the video".into(),
        source: Box::new(error),
    }
}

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
        let sound = mix(request, cancel)?;
        let mixed = started.elapsed();
        let mut writer = Mp4Writer::create(
            &request.output,
            VideoFormat {
                width: canvas.width,
                height: canvas.height,
                frame_rate: rate,
            },
        )?;
        let gpu = Gpu::headless().map_err(graphics)?;
        let mut painter = Painter {
            request,
            compositor: Compositor::new(gpu, (canvas.width, canvas.height)),
            text: TextEngine::default(),
            readers: HashMap::new(),
        };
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
            let mut painted = Ok(());
            for index in 0..total {
                if cancel.is_cancelled() {
                    painted = Err(MediaError::Cancelled);
                    break;
                }
                let frame = match painter.paint(rate.time_of_frame(index)) {
                    Ok(frame) => frame,
                    Err(error) => {
                        painted = Err(error);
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
            painted?;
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

fn mix(request: &ExportRequest, cancel: &CancelFlag) -> Result<Vec<[f32; 2]>, MediaError> {
    let mut output = vec![[0.0; 2]; frames(request.timeline.duration())];
    for clip in audible_clips(&request.timeline) {
        let (Content::Asset { asset_id, .. }, Some(range)) = (&clip.content, clip.source_range())
        else {
            continue;
        };
        let Some(asset) = request.assets.get(asset_id) else {
            continue;
        };
        let samples = read_audio(&asset.path, Some(range), MIX, cancel)?;
        mix_clip(clip, samples.as_chunks::<2>().0, &mut output);
    }
    limit(&mut output);
    Ok(output)
}

struct Painter<'a> {
    request: &'a ExportRequest,
    compositor: Compositor,
    text: TextEngine,
    readers: HashMap<ClipId, VideoReader>,
}

impl Painter<'_> {
    fn paint(&mut self, time: TimeCode) -> Result<Nv12Frame, MediaError> {
        let layers = layers_at(&self.request.timeline, time);
        self.readers
            .retain(|clip, _| layers.iter().any(|layer| layer.clip == *clip));
        for layer in &layers {
            if let LayerSource::Media { asset, time } = layer.source {
                self.advance(layer.clip, asset, time)?;
            }
        }
        let canvas = self.request.timeline.canvas();
        let size = (canvas.width, canvas.height);
        let texts: Vec<Option<Arc<TextImage>>> = layers
            .iter()
            .map(|layer| match layer.source {
                LayerSource::Media { .. } => None,
                LayerSource::Title(title) => Some(self.text.title(title, size)),
                LayerSource::Caption {
                    words,
                    style,
                    elapsed,
                } => Some(self.text.caption(words, style, elapsed, size)),
            })
            .collect();
        let drawings: Vec<_> = layers
            .iter()
            .zip(&texts)
            .filter_map(|(layer, text)| {
                let pixels = match text {
                    Some(image) => Pixels::Text(image),
                    None => {
                        let reader = self.readers.get(&layer.clip)?;
                        Pixels::Video(planes(reader.current()?, reader.rotation()))
                    }
                };
                Some(drawing(layer, pixels))
            })
            .collect();
        self.compositor.render(&drawings).map_err(graphics)
    }

    fn advance(&mut self, clip: ClipId, asset: AssetId, time: TimeCode) -> Result<(), MediaError> {
        let Some(asset) = self.request.assets.get(&asset) else {
            return Ok(());
        };
        let reader = match self.readers.entry(clip) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(VideoReader::open(&asset.path)?)
            }
        };
        let time = if asset.info.kind == MediaKind::Image {
            TimeCode::ZERO
        } else {
            time + TIMING_MARGIN
        };
        reader.picture_at(time)?;
        Ok(())
    }
}

fn drawing<'a>(layer: &Layer<'_>, pixels: Pixels<'a>) -> Drawing<'a> {
    Drawing {
        clip: layer.clip,
        pixels,
        fit: layer.fit,
        x: layer.x,
        y: layer.y,
        scale: layer.scale,
        rotation_degrees: layer.rotation_degrees,
        opacity: layer.opacity,
        color: layer.color,
    }
}

fn planes(picture: &Picture, rotation_degrees: i32) -> Planes<'_> {
    Planes {
        size: (picture.width(), picture.height()),
        data: [0, 1, 2].map(|index| picture.plane(index)),
        strides: [0, 1, 2].map(|index| picture.stride(index)),
        depth: match picture.depth {
            Depth::Eight => SampleDepth::Eight,
            Depth::Ten => SampleDepth::Ten,
        },
        matrix: match picture.matrix {
            ColorMatrix::Bt601 => Matrix::Bt601,
            ColorMatrix::Bt709 => Matrix::Bt709,
            ColorMatrix::Bt2020 => Matrix::Bt2020,
        },
        transfer: match picture.transfer {
            Transfer::Sdr => TransferCurve::Sdr,
            Transfer::Hlg => TransferCurve::Hlg,
            Transfer::Pq => TransferCurve::Pq,
        },
        full_range: picture.full_range,
        rotation_degrees,
        version: picture.time.ticks(),
    }
}
