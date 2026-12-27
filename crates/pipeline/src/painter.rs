use domain::{
    Asset, AssetId, BlendMode, CameraLog, ClipId, ColorAdjust, ColorStepId, Cube, Fit, MaskShape,
    MediaError, MediaKind, TimeCode, Timeline,
};
use media_io::{ColorMatrix, Depth, Picture, Transfer, VideoReader};
use render::{
    Change, Compositor, Drawing, Grading, Layer, LayerSource, MaskArea, Matrix, Nv12Frame, Pixels,
    Planes, RenderError, SampleDepth, TextEngine, TextImage, TransferCurve, clips_near, layers_at,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use video_surface::{GpuHandle, SurfaceFrame};

const TIMING_MARGIN: TimeCode = TimeCode::from_millis(1);
const KEPT_OPEN: TimeCode = TimeCode::from_millis(2000);

type Prepared = (ClipId, Opened);
type Assets = HashMap<AssetId, Asset>;

pub(crate) fn graphics(error: RenderError) -> MediaError {
    MediaError::Failed {
        context: "draw the video".into(),
        source: Box::new(error),
    }
}

struct Opened {
    asset: AssetId,
    path: PathBuf,
    reader: VideoReader,
}

pub(crate) enum Side {
    WithoutColor(Arc<Timeline>),
    Still(video_surface::Picture),
}

#[derive(Default)]
pub(crate) struct Viewed {
    pub(crate) side: Option<(Side, f32)>,
    pub(crate) revealed: Option<ColorStepId>,
}

pub(crate) struct Painter {
    side: ClipId,
    size: (u32, u32),
    compositor: Compositor,
    text: TextEngine,
    cubes: HashMap<String, Option<Cube>>,
    readers: HashMap<ClipId, Opened>,
    warming: HashSet<ClipId>,
    unreadable: Option<HashSet<ClipId>>,
    ready: Sender<Prepared>,
    prepared: Receiver<Prepared>,
}

impl Painter {
    pub(crate) fn new(gpu: GpuHandle, size: (u32, u32), fonts: &Path) -> Self {
        Self::on(Compositor::new(gpu, size), size, fonts)
    }

    pub(crate) fn in_hdr(gpu: GpuHandle, size: (u32, u32), fonts: &Path) -> Self {
        Self::on(Compositor::in_hdr(gpu, size), size, fonts)
    }

    fn on(compositor: Compositor, size: (u32, u32), fonts: &Path) -> Self {
        let (ready, prepared) = channel();
        Self {
            side: ClipId::generate(),
            size,
            compositor,
            text: TextEngine::new(fonts.to_owned()),
            cubes: HashMap::new(),
            readers: HashMap::new(),
            warming: HashSet::new(),
            unreadable: None,
            ready,
            prepared,
        }
    }

    pub(crate) fn leaving_out_unreadable_clips(self) -> Self {
        Self {
            unreadable: Some(HashSet::new()),
            ..self
        }
    }

    pub(crate) const fn size(&self) -> (u32, u32) {
        self.size
    }

    pub(crate) fn surface(&self, sequence: u64) -> SurfaceFrame {
        SurfaceFrame {
            view: self.compositor.composed().clone(),
            size: self.size,
            sequence,
        }
    }

    pub(crate) fn sample(&self) -> Result<Vec<u8>, MediaError> {
        self.compositor.sample().map_err(graphics)
    }

    pub(crate) fn render(
        &mut self,
        timeline: &Timeline,
        assets: &Assets,
        time: TimeCode,
    ) -> Result<Nv12Frame, MediaError> {
        self.draw((timeline, None), assets, time, |compositor, drawings| {
            compositor.render(drawings).map_err(graphics)
        })
    }

    pub(crate) fn compose(
        &mut self,
        timeline: &Timeline,
        assets: &Assets,
        time: TimeCode,
        viewed: &Viewed,
    ) -> Result<(), MediaError> {
        let side = self.side;
        let shown = (timeline, viewed.revealed);
        let Some((other, split)) = &viewed.side else {
            return self.draw(shown, assets, time, |compositor, drawings| {
                compositor.compose(drawings);
                Ok(())
            });
        };
        match other {
            Side::WithoutColor(plain) => {
                self.draw((plain, None), assets, time, |compositor, drawings| {
                    compositor.compose_side(side, drawings);
                    Ok(())
                })?;
            }
            Side::Still(picture) => self.compositor.keep_side(side, picture),
        }
        self.draw(shown, assets, time, |compositor, drawings| {
            let mut every = drawings.to_vec();
            every.push(beside(side, *split));
            compositor.compose(&every);
            Ok(())
        })
    }

    pub(crate) fn prepare(&mut self, timeline: &Timeline, assets: &Assets, ahead: TimeCode) {
        let layers = layers_at(timeline, ahead);
        for layer in layers.iter().flat_map(Layer::with_nested) {
            let LayerSource::Media { asset, from, .. } = layer.source else {
                continue;
            };
            let known = self.readers.contains_key(&layer.clip);
            let Some(asset) = assets.get(&asset) else {
                continue;
            };
            if known || !self.warming.insert(layer.clip) {
                continue;
            }
            let (id, path, still) = (asset.id, asset.path.clone(), is_still(asset));
            let (clip, sender) = (layer.clip, self.ready.clone());
            std::thread::spawn(move || {
                if let Some(reader) = opened(&path, still, from)
                    && let prepared = (
                        clip,
                        Opened {
                            asset: id,
                            path,
                            reader,
                        },
                    )
                    && sender.send(prepared).is_err()
                {
                    tracing::debug!("a prepared clip was no longer needed");
                }
            });
        }
    }

    fn draw<T>(
        &mut self,
        (timeline, revealed): (&Timeline, Option<ColorStepId>),
        assets: &Assets,
        time: TimeCode,
        finish: impl FnOnce(&mut Compositor, &[Drawing<'_>]) -> Result<T, MediaError>,
    ) -> Result<T, MediaError> {
        let mut layers = layers_at(timeline, time);
        if let Some(step) = revealed {
            for layer in &mut layers {
                layer.reveal(step);
            }
        }
        while let Ok((clip, opened)) = self.prepared.try_recv() {
            self.warming.remove(&clip);
            self.readers.entry(clip).or_insert(opened);
        }
        let every: Vec<_> = layers.iter().flat_map(Layer::with_nested).collect();
        let mut near = clips_near(timeline, time, KEPT_OPEN);
        near.extend(every.iter().map(|layer| layer.clip));
        self.readers.retain(|clip, _| near.contains(clip));
        for layer in &every {
            if let LayerSource::Media { asset, time, .. } = layer.source
                && let Some(asset) = assets.get(&asset)
            {
                let read = self.advance(layer.clip, asset, time);
                self.leave_out(layer.clip, read)?;
            }
        }
        for path in every.iter().filter_map(|layer| Some(&layer.lut?.path)) {
            if !self.cubes.contains_key(path) {
                self.cubes.insert(path.clone(), cube(path));
            }
        }
        let texts: HashMap<ClipId, Arc<TextImage>> = every
            .iter()
            .filter_map(|layer| {
                let image = self
                    .text
                    .layer(&layer.source, timeline.text_style(), self.size)?;
                Some((layer.clip, image))
            })
            .collect();
        let ready = Ready {
            readers: &self.readers,
            cubes: &self.cubes,
            texts: &texts,
        };
        let drawings = ready.drawings(&mut self.compositor, &layers);
        finish(&mut self.compositor, &drawings)
    }

    fn leave_out(&mut self, clip: ClipId, read: Result<(), MediaError>) -> Result<(), MediaError> {
        match (&mut self.unreadable, read) {
            (Some(known), Err(error)) => {
                self.readers.remove(&clip);
                if known.insert(clip) {
                    tracing::warn!(%error, "a clip is left out of the picture");
                }
                Ok(())
            }
            (_, read) => read,
        }
    }

    fn advance(&mut self, clip: ClipId, asset: &Asset, time: TimeCode) -> Result<(), MediaError> {
        if self
            .readers
            .get(&clip)
            .is_some_and(|opened| opened.asset != asset.id || opened.path != asset.path)
        {
            self.readers.remove(&clip);
        }
        let opened = match self.readers.entry(clip) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert(Opened {
                asset: asset.id,
                path: asset.path.clone(),
                reader: VideoReader::open(&asset.path)?,
            }),
        };
        opened.reader.picture_at(moment(is_still(asset), time))?;
        Ok(())
    }
}

struct Ready<'a> {
    readers: &'a HashMap<ClipId, Opened>,
    cubes: &'a HashMap<String, Option<Cube>>,
    texts: &'a HashMap<ClipId, Arc<TextImage>>,
}

impl<'a> Ready<'a> {
    fn drawings(&self, compositor: &mut Compositor, layers: &'a [Layer<'a>]) -> Vec<Drawing<'a>> {
        layers
            .iter()
            .filter_map(|layer| {
                let pixels = self.pixels(compositor, layer)?;
                let grading = layer.lut.and_then(|lut| {
                    Some(Grading {
                        name: &lut.path,
                        cube: self.cubes.get(&lut.path)?.as_ref()?,
                        strength: lut.strength,
                    })
                });
                Some(Drawing {
                    grading,
                    ..drawing(layer, pixels)
                })
            })
            .collect()
    }

    fn pixels(&self, compositor: &mut Compositor, layer: &'a Layer<'a>) -> Option<Pixels<'a>> {
        Some(match &layer.source {
            LayerSource::Media { .. } => {
                let reader = &self.readers.get(&layer.clip)?.reader;
                let picture = reader.current()?;
                let planes = planes(picture, reader.rotation());
                Pixels::Video(Planes {
                    transfer: recorded(layer.camera).unwrap_or(planes.transfer),
                    steady: layer.steady.map(|own| own.at(picture.time).view),
                    ..planes
                })
            }
            LayerSource::Title { .. } | LayerSource::Caption { .. } | LayerSource::Shape { .. } => {
                Pixels::Text(self.texts.get(&layer.clip)?)
            }
            LayerSource::Adjustment => Pixels::Below,
            LayerSource::Nested(inner) => {
                let drawings = self.drawings(compositor, inner);
                compositor.compose_nested(layer.clip, &drawings);
                Pixels::Nested
            }
            LayerSource::Swap(swap) => {
                let mut drawn = |side: &'a Option<Layer<'a>>| {
                    let key = side.as_ref()?.clip.within(layer.clip);
                    let drawings = self.drawings(compositor, side.as_slice());
                    compositor.compose_nested(key, &drawings);
                    Some(key)
                };
                Pixels::Change(Change {
                    kind: swap.kind,
                    progress: swap.progress,
                    before: drawn(&swap.before),
                    after: drawn(&swap.after),
                })
            }
        })
    }
}

fn cube(path: &str) -> Option<Cube> {
    let found = std::fs::read_to_string(path)
        .ok()
        .and_then(|content| Cube::parse(&content));
    if found.is_none() {
        tracing::warn!("a color file is missing or not valid");
    }
    found
}

fn is_still(asset: &Asset) -> bool {
    asset.info.kind == MediaKind::Image
}

fn moment(still: bool, time: TimeCode) -> TimeCode {
    if still {
        TimeCode::ZERO
    } else {
        time + TIMING_MARGIN
    }
}

fn opened(path: &Path, still: bool, start: TimeCode) -> Option<VideoReader> {
    let result = VideoReader::open(path).and_then(|mut reader| {
        reader.picture_at(moment(still, start))?;
        Ok(reader)
    });
    result
        .inspect_err(|error| tracing::warn!(%error, "a clip could not be prepared"))
        .ok()
}

fn beside<'a>(side: ClipId, split: f32) -> Drawing<'a> {
    Drawing {
        clip: side,
        pixels: Pixels::Nested,
        fit: Fit::Contain,
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotation_degrees: 0.0,
        opacity: 1.0,
        color: ColorAdjust::default(),
        grading: None,
        mask: Some(MaskArea {
            shape: MaskShape::Rectangle,
            x: split / 2.0,
            y: 0.5,
            width: split.max(0.001),
            height: 2.0,
            feather: 0.0,
            inverted: false,
        }),
        effects: &[],
        blend: BlendMode::Normal,
    }
}

fn drawing<'a>(layer: &'a Layer<'a>, pixels: Pixels<'a>) -> Drawing<'a> {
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
        grading: None,
        mask: layer.mask,
        effects: &layer.effects,
        blend: layer.blend,
    }
}

const fn recorded(camera: CameraLog) -> Option<TransferCurve> {
    Some(match camera {
        CameraLog::None => return None,
        CameraLog::SLog3 => TransferCurve::SLog3,
        CameraLog::CLog3 => TransferCurve::CLog3,
        CameraLog::VLog => TransferCurve::VLog,
        CameraLog::DLog => TransferCurve::DLog,
    })
}

fn planes(picture: &Picture, rotation_degrees: i32) -> Planes<'_> {
    Planes {
        size: (picture.width(), picture.height()),
        data: [0, 1, 2].map(|index| picture.plane(index)),
        strides: [0, 1, 2].map(|index| picture.stride(index)),
        alpha: picture
            .transparent
            .then(|| (picture.plane(3), picture.stride(3))),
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
        steady: None,
    }
}
