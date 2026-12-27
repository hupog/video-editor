use crate::effects::{ActiveEffect, Frame, Pass, Plan, Spot};
use crate::gpu::RenderError;
use crate::light::Light;
use crate::passes::{Passes, Work};
use crate::scene::MaskArea;
use crate::text::TextImage;
use bytemuck::{Pod, Zeroable};
use domain::{
    BlendMode, ClipId, ColorAdjust, Cube, Fit, KeyScreen, MaskShape, SteadyView, TransitionKind,
};
use half::f16;
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::Arc;
use video_surface::{GpuHandle, SAMPLE_SIDE};

const MAX_LAYERS: usize = 64;
const MAX_NESTED: usize = 32;
const UNIFORM_STRIDE: usize = 256;
const COMPOSED: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleDepth {
    Eight,
    Ten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    Bt709,
    Bt2020,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferCurve {
    Sdr,
    Hlg,
    Pq,
    SLog3,
    CLog3,
    VLog,
    DLog,
}

#[derive(Clone, Copy, Debug)]
pub struct Planes<'a> {
    pub size: (u32, u32),
    pub data: [&'a [u8]; 3],
    pub strides: [usize; 3],
    pub alpha: Option<(&'a [u8], usize)>,
    pub depth: SampleDepth,
    pub matrix: Matrix,
    pub transfer: TransferCurve,
    pub full_range: bool,
    pub rotation_degrees: i32,
    pub version: i64,
    pub steady: Option<SteadyView>,
}

#[derive(Clone, Copy, Debug)]
pub enum Pixels<'a> {
    Video(Planes<'a>),
    Text(&'a TextImage),
    Below,
    Nested,
    Change(Change),
}

#[derive(Clone, Copy, Debug)]
pub struct Change {
    pub kind: TransitionKind,
    pub progress: f32,
    pub before: Option<ClipId>,
    pub after: Option<ClipId>,
}

#[derive(Clone, Copy, Debug)]
pub struct Drawing<'a> {
    pub clip: ClipId,
    pub pixels: Pixels<'a>,
    pub fit: Fit,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation_degrees: f32,
    pub opacity: f32,
    pub color: ColorAdjust,
    pub grading: Option<Grading<'a>>,
    pub mask: Option<MaskArea>,
    pub effects: &'a [ActiveEffect],
    pub blend: BlendMode,
}

impl Drawing<'_> {
    fn is_worked(&self) -> bool {
        let is_below = matches!(self.pixels, Pixels::Below);
        let is_blended = self.blend != BlendMode::Normal && !is_below;
        let is_changed = self.effects.iter().any(ActiveEffect::is_seen);
        is_changed || is_blended || matches!(self.pixels, Pixels::Change(_))
    }
}

struct Worked {
    plan: Plan,
    steps: u32,
    start: u32,
    finish: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Grading<'a> {
    pub name: &'a str,
    pub cube: &'a Cube,
    pub strength: f32,
}

#[derive(Clone, Debug)]
pub struct Nv12Frame {
    pub luma: Vec<u8>,
    pub chroma: Vec<u8>,
    pub stride: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    origin: [f32; 2],
    axis_x: [f32; 2],
    axis_y: [f32; 2],
    uv_origin: [f32; 2],
    uv_x: [f32; 2],
    uv_y: [f32; 2],
    grade: [f32; 4],
    red_weight: f32,
    blue_weight: f32,
    transfer: f32,
    full_range: f32,
    opacity: f32,
    wide_gamut: f32,
    padding: [f32; 2],
    tone: [f32; 4],
    key: [f32; 4],
    shadow_tint: [f32; 4],
    midtone_tint: [f32; 4],
    highlight_tint: [f32; 4],
    curve: [f32; 4],
    shape: [f32; 4],
    mask_place: [f32; 4],
    mask_look: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    size: (u32, u32),
    transparent: bool,
    format: wgpu::TextureFormat,
}

struct Uploaded {
    shape: Shape,
    textures: Vec<wgpu::Texture>,
    views: Vec<wgpu::TextureView>,
    group: wgpu::BindGroup,
    version: Option<i64>,
    text: Option<Arc<Vec<u8>>>,
    frame: u64,
}

pub struct Compositor {
    gpu: GpuHandle,
    size: (u32, u32),
    video: wgpu::RenderPipeline,
    text: wgpu::RenderPipeline,
    adjusted: wgpu::RenderPipeline,
    nested: wgpu::RenderPipeline,
    backdrop: (wgpu::Texture, wgpu::BindGroup, wgpu::TextureView),
    luma: wgpu::RenderPipeline,
    chroma: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    shared: Shared,
    no_cube: wgpu::BindGroup,
    cubes: HashMap<String, wgpu::BindGroup>,
    composed: wgpu::TextureView,
    luma_group: wgpu::BindGroup,
    chroma_group: wgpu::BindGroup,
    sampler: (wgpu::RenderPipeline, wgpu::BindGroup),
    sample: (wgpu::Texture, wgpu::Buffer),
    planes: [wgpu::Texture; 2],
    readback: wgpu::Buffer,
    stride: u32,
    uploads: HashMap<ClipId, Uploaded>,
    frame: u64,
    light: Light,
    passes: Option<Passes>,
    transparent: wgpu::TextureView,
}

impl Compositor {
    pub fn new(gpu: GpuHandle, size: (u32, u32)) -> Self {
        Self::lit(gpu, size, Light::White)
    }

    pub fn in_hdr(gpu: GpuHandle, size: (u32, u32)) -> Self {
        Self::lit(gpu, size, Light::Highlights)
    }

    fn lit(gpu: GpuHandle, size: (u32, u32), light: Light) -> Self {
        let device = &gpu.device;
        let shader = light.shader(device, "compositor", include_str!("compositor.wgsl"));
        let uniform_layout = uniform_layout(device);
        let texture_layout = texture_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            bind_group_layouts: &[&uniform_layout, &texture_layout],
            ..wgpu::PipelineLayoutDescriptor::default()
        });
        let pass = |vertex, fragment, format, layout| {
            pipeline(device, &shader, (vertex, fragment), format, layout)
        };
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let [video, text, nested, adjusted] = [
            ("video", over),
            ("pixels", over),
            ("nested", over),
            ("adjusted", SAME_SHAPE),
        ]
        .map(|(name, blend)| pass("quad", name, COMPOSED, Some((&layout, blend))));
        let luma = pass("screen", "luma", wgpu::TextureFormat::R8Unorm, None);
        let chroma = pass("screen", "chroma", wgpu::TextureFormat::Rg8Unorm, None);
        let sampling = pass("screen", "sample", wgpu::TextureFormat::Rgba8Unorm, None);
        let sampler = linear_sampler(device);
        let shared = Shared {
            layout: uniform_layout,
            uniforms: uniform_buffer(device),
            sampler: sampler.clone(),
        };
        let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let composed = view(&composed_target(device, size));
        let backdrop = backdrop(device, &texture_layout, size);
        let screen_group = |pipeline: &wgpu::RenderPipeline| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&composed),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            })
        };
        let planes = [
            (size, wgpu::TextureFormat::R8Unorm),
            ((size.0 / 2, size.1 / 2), wgpu::TextureFormat::Rg8Unorm),
        ]
        .map(|(size, format)| {
            texture(
                device,
                Shape {
                    size,
                    transparent: false,
                    format,
                },
                target | wgpu::TextureUsages::COPY_SRC,
            )
        });
        let stride = size.0.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(stride) * u64::from(size.1 + size.1 / 2),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            luma_group: screen_group(&luma),
            chroma_group: screen_group(&chroma),
            sample: sample_target(device),
            sampler: (sampling.clone(), screen_group(&sampling)),
            size,
            video,
            text,
            adjusted,
            nested,
            backdrop,
            luma,
            chroma,
            no_cube: uniform_group(&gpu, &shared, &NEUTRAL),
            texture_layout,
            shared,
            cubes: HashMap::new(),
            composed,
            planes,
            readback,
            stride,
            uploads: HashMap::new(),
            frame: 0,
            light,
            passes: None,
            transparent: view(&composed_target(&gpu.device, (1, 1))),
            gpu,
        }
    }

    pub const fn composed(&self) -> &wgpu::TextureView {
        &self.composed
    }

    pub fn compose(&mut self, drawings: &[Drawing<'_>]) {
        let mut encoder = self.encoder();
        self.draw_frame(&mut encoder, drawings);
        self.gpu.queue.submit([encoder.finish()]);
    }

    pub fn compose_nested(&mut self, clip: ClipId, drawings: &[Drawing<'_>]) {
        self.compose_apart(clip, drawings, wgpu::Color::TRANSPARENT);
    }

    pub fn compose_side(&mut self, clip: ClipId, drawings: &[Drawing<'_>]) {
        self.compose_apart(clip, drawings, wgpu::Color::BLACK);
    }

    pub fn keep_side(&mut self, clip: ClipId, picture: &wgpu::TextureView) {
        let kept = Uploaded {
            shape: Shape {
                size: self.size,
                transparent: true,
                format: COMPOSED,
            },
            group: same_everywhere(&self.gpu.device, &self.texture_layout, picture),
            textures: Vec::new(),
            views: vec![picture.clone()],
            version: None,
            text: None,
            frame: self.frame,
        };
        self.uploads.insert(clip, kept);
    }

    fn compose_apart(&mut self, clip: ClipId, drawings: &[Drawing<'_>], background: wgpu::Color) {
        let drawn = |own: &&Uploaded| own.shape.format == COMPOSED && own.frame == self.frame;
        if self.uploads.values().filter(drawn).count() >= MAX_NESTED {
            self.uploads.remove(&clip);
            return;
        }
        let shape = Shape {
            size: self.size,
            transparent: true,
            format: COMPOSED,
        };
        let target = view(&self.uploaded(clip, shape).textures[0]);
        let mut encoder = self.encoder();
        self.draw(&mut encoder, &target, drawings, background);
        self.gpu.queue.submit([encoder.finish()]);
    }

    fn draw_frame(&mut self, encoder: &mut wgpu::CommandEncoder, drawings: &[Drawing<'_>]) {
        let target = self.composed.clone();
        self.draw(encoder, &target, drawings, wgpu::Color::BLACK);
        let frame = self.frame;
        self.uploads.retain(|_, uploaded| uploaded.frame == frame);
        self.frame += 1;
    }

    pub fn sample(&self) -> Result<Vec<u8>, RenderError> {
        let (texture, buffer) = &self.sample;
        let mut encoder = self.encoder();
        let target = view(texture);
        let mut pass = begin(&mut encoder, &target);
        pass.set_pipeline(&self.sampler.0);
        pass.set_bind_group(0, &self.sampler.1, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SAMPLE_SIDE * 4),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.gpu.queue.submit([encoder.finish()]);
        wait_for(&self.gpu, buffer)?;
        let content = buffer.slice(..).get_mapped_range().to_vec();
        buffer.unmap();
        Ok(content)
    }

    pub fn render(&mut self, drawings: &[Drawing<'_>]) -> Result<Nv12Frame, RenderError> {
        let mut encoder = self.encoder();
        self.draw_frame(&mut encoder, drawings);
        for (plane, pipeline, group) in [
            (&self.planes[0], &self.luma, &self.luma_group),
            (&self.planes[1], &self.chroma, &self.chroma_group),
        ] {
            let view = view(plane);
            let mut pass = begin(&mut encoder, &view);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        let luma_bytes = u64::from(self.stride) * u64::from(self.size.1);
        for (plane, offset) in self.planes.iter().zip([0, luma_bytes]) {
            encoder.copy_texture_to_buffer(
                plane.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(self.stride),
                        rows_per_image: None,
                    },
                },
                plane.size(),
            );
        }
        self.gpu.queue.submit([encoder.finish()]);
        self.read(luma_bytes)
    }

    fn read(&self, luma_bytes: u64) -> Result<Nv12Frame, RenderError> {
        wait_for(&self.gpu, &self.readback)?;
        let frame = Nv12Frame {
            luma: self
                .readback
                .slice(..luma_bytes)
                .get_mapped_range()
                .to_vec(),
            chroma: self
                .readback
                .slice(luma_bytes..)
                .get_mapped_range()
                .to_vec(),
            stride: self.stride as usize,
        };
        self.readback.unmap();
        Ok(frame)
    }

    fn encoder(&self) -> wgpu::CommandEncoder {
        self.gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
    }

    fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        drawings: &[Drawing<'_>],
        background: wgpu::Color,
    ) {
        let drawings = &drawings[..drawings.len().min(MAX_LAYERS)];
        for (index, drawing) in drawings.iter().enumerate() {
            self.upload(drawing);
            if let Some(grading) = drawing.grading
                && !self.cubes.contains_key(grading.name)
            {
                let group = uniform_group(&self.gpu, &self.shared, grading.cube);
                self.cubes.insert(grading.name.to_owned(), group);
            }
            self.write_uniforms(index, &uniforms(drawing, self.size));
        }
        let worked = self.plan(drawings);
        let mut pass = pass_over(encoder, target, wgpu::LoadOp::Clear(background));
        for ((index, drawing), worked) in drawings.iter().enumerate().zip(&worked) {
            if let Some(worked) = worked {
                drop(pass);
                self.work(encoder, target, (index, drawing), worked);
                pass = pass_over(encoder, target, wgpu::LoadOp::Load);
                continue;
            }
            if matches!(drawing.pixels, Pixels::Below) {
                drop(pass);
                self.keep_below(encoder, target);
                pass = pass_over(encoder, target, wgpu::LoadOp::Load);
            }
            self.paint(&mut pass, drawing, index);
        }
    }

    fn write_uniforms(&self, slot: usize, uniforms: &Uniforms) {
        self.gpu.queue.write_buffer(
            &self.shared.uniforms,
            (slot * UNIFORM_STRIDE) as u64,
            bytemuck::bytes_of(uniforms),
        );
    }

    fn keep_below(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        encoder.copy_texture_to_texture(
            target.texture().as_image_copy(),
            self.backdrop.0.as_image_copy(),
            self.backdrop.0.size(),
        );
    }

    fn paint(&self, pass: &mut wgpu::RenderPass<'_>, drawing: &Drawing<'_>, slot: usize) {
        let (pipeline, textures) = match (&drawing.pixels, self.uploads.get(&drawing.clip)) {
            (Pixels::Video(_), Some(uploaded)) => (&self.video, &uploaded.group),
            (Pixels::Text(_), Some(uploaded)) => (&self.text, &uploaded.group),
            (Pixels::Nested, Some(uploaded)) => (&self.nested, &uploaded.group),
            (Pixels::Below, _) => (&self.adjusted, &self.backdrop.1),
            _ => return,
        };
        let cube = drawing
            .grading
            .and_then(|grading| self.cubes.get(grading.name));
        let shared = cube.unwrap_or(&self.no_cube);
        draw_quad(pass, pipeline, [shared, textures], slot);
    }

    fn plan(&mut self, drawings: &[Drawing<'_>]) -> Vec<Option<Worked>> {
        if !drawings.iter().any(Drawing::is_worked) {
            return drawings.iter().map(|_| None).collect();
        }
        for (index, drawing) in drawings
            .iter()
            .enumerate()
            .filter(|(_, own)| own.is_worked())
        {
            let alone = Drawing {
                opacity: 1.0,
                mask: drawing
                    .mask
                    .filter(|_| !matches!(drawing.pixels, Pixels::Below)),
                ..*drawing
            };
            self.write_uniforms(MAX_LAYERS + index, &uniforms(&alone, self.size));
            if matches!(drawing.pixels, Pixels::Below) {
                let finish = Drawing {
                    color: ColorAdjust::default(),
                    grading: None,
                    ..*drawing
                };
                self.write_uniforms(index, &uniforms(&finish, self.size));
            }
        }
        let (size, light) = (self.size, self.light);
        let gpu = &self.gpu;
        let passes = self
            .passes
            .get_or_insert_with(|| Passes::new(gpu.clone(), size, light));
        passes.forget_old_curves();
        for drawing in drawings {
            passes.keep_curves(drawing.effects);
        }
        let canvas = lengths(size);
        let planned = drawings
            .iter()
            .map(|drawing| {
                drawing.is_worked().then(|| {
                    let frame = frame(&uniforms(drawing, size), canvas);
                    let plan = Plan::new(drawing.effects, frame, canvas);
                    let offsets: Vec<_> = plan
                        .steps
                        .iter()
                        .map(|step| passes.queue(step.data.bytes()))
                        .collect();
                    let start = match drawing.pixels {
                        Pixels::Change(change) => {
                            let Change { kind, progress, .. } = change;
                            passes.queue(bytemuck::bytes_of(&Pass::between(kind, progress, canvas)))
                        }
                        _ => 0,
                    };
                    Worked {
                        plan,
                        steps: offsets.first().copied().unwrap_or(0),
                        start,
                        finish: passes.queue(bytemuck::bytes_of(&Pass::finish(
                            drawing.blend,
                            drawing.opacity,
                        ))),
                    }
                })
            })
            .collect();
        passes.send();
        planned
    }

    fn side(&self, clip: Option<ClipId>) -> &wgpu::TextureView {
        let drawn = clip.and_then(|clip| self.uploads.get(&clip));
        drawn.map_or(&self.transparent, |uploaded| &uploaded.views[0])
    }

    fn work(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        (index, drawing): (usize, &Drawing<'_>),
        worked: &Worked,
    ) {
        let Some(passes) = &self.passes else {
            return;
        };
        let first = passes.picture(Spot::Full(0));
        let is_below = matches!(drawing.pixels, Pixels::Below);
        if let Pixels::Change(change) = drawing.pixels {
            let sides = [self.side(change.before), self.side(change.after)];
            passes.draw(encoder, Work::Between, sides, first, worked.start);
        } else {
            let mut load = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            if is_below {
                self.keep_below(encoder, target);
                encoder.copy_texture_to_texture(
                    target.texture().as_image_copy(),
                    first.texture().as_image_copy(),
                    first.texture().size(),
                );
                load = wgpu::LoadOp::Load;
            }
            let mut pass = pass_over(encoder, first, load);
            self.paint(&mut pass, drawing, MAX_LAYERS + index);
        }
        passes.run(encoder, &worked.plan, worked.steps);
        let result = passes.picture(worked.plan.result());
        if is_below {
            let textures = same_everywhere(&self.gpu.device, &self.texture_layout, result);
            let mut pass = pass_over(encoder, target, wgpu::LoadOp::Load);
            let groups = [&self.no_cube, &textures];
            draw_quad(&mut pass, &self.adjusted, groups, index);
        } else if drawing.blend == BlendMode::Normal {
            let pictures = [result, result];
            passes.draw(encoder, Work::Placed, pictures, target, worked.finish);
        } else {
            self.keep_below(encoder, target);
            let pictures = [result, &self.backdrop.2];
            passes.draw(encoder, Work::Blended, pictures, target, worked.finish);
        }
    }

    fn upload(&mut self, drawing: &Drawing<'_>) {
        let (shape, version) = match drawing.pixels {
            Pixels::Below | Pixels::Change(_) => return,
            Pixels::Nested => {
                if let Some(uploaded) = self.uploads.get_mut(&drawing.clip) {
                    uploaded.frame = self.frame;
                }
                return;
            }
            Pixels::Video(planes) => {
                let format = match planes.depth {
                    SampleDepth::Eight => wgpu::TextureFormat::R8Unorm,
                    SampleDepth::Ten => wgpu::TextureFormat::R16Float,
                };
                let size = planes.size;
                let transparent = planes.alpha.is_some();
                let shape = Shape {
                    size,
                    transparent,
                    format,
                };
                (shape, Some(planes.version))
            }
            Pixels::Text(image) => (
                Shape {
                    size: (image.width, image.height),
                    transparent: false,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                },
                None,
            ),
        };
        let queue = self.gpu.queue.clone();
        let uploaded = self.uploaded(drawing.clip, shape);
        if version.is_some() && uploaded.version == version {
            return;
        }
        uploaded.version = version;
        match drawing.pixels {
            Pixels::Below | Pixels::Nested | Pixels::Change(_) => {}
            Pixels::Text(image) => {
                let same = |known: &Arc<Vec<u8>>| Arc::ptr_eq(known, &image.pixels);
                if !uploaded.text.as_ref().is_some_and(same) {
                    let stride = image.width as usize * 4;
                    write(&queue, &uploaded.textures[0], &image.pixels, stride);
                    uploaded.text = Some(Arc::clone(&image.pixels));
                }
            }
            Pixels::Video(planes) => {
                let layers = planes.data.into_iter().zip(planes.strides);
                for (texture, (data, stride)) in
                    uploaded.textures.iter().zip(layers.chain(planes.alpha))
                {
                    match planes.depth {
                        SampleDepth::Eight => write(&queue, texture, data, stride),
                        SampleDepth::Ten => {
                            write(&queue, texture, &ten_bit(data), stride);
                        }
                    }
                }
            }
        }
    }

    fn uploaded(&mut self, clip: ClipId, shape: Shape) -> &mut Uploaded {
        let same = |uploaded: Uploaded| (uploaded.shape == shape).then_some(uploaded);
        let kept = self.uploads.remove(&clip).and_then(same);
        let mut uploaded = kept.unwrap_or_else(|| self.allocate(shape));
        uploaded.frame = self.frame;
        self.uploads.entry(clip).insert_entry(uploaded).into_mut()
    }

    fn allocate(&self, shape: Shape) -> Uploaded {
        let (width, height) = shape.size;
        let drawn_here = shape.format == COMPOSED;
        let usage = if drawn_here {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
        } else {
            wgpu::TextureUsages::COPY_DST
        };
        let sizes = if drawn_here || shape.format == wgpu::TextureFormat::Rgba8Unorm {
            vec![shape.size]
        } else {
            let half = (width.div_ceil(2), height.div_ceil(2));
            let mut sizes = vec![shape.size, half, half];
            sizes.extend(shape.transparent.then_some(shape.size));
            sizes
        };
        let textures: Vec<_> = sizes
            .into_iter()
            .map(|size| {
                texture(
                    &self.gpu.device,
                    Shape { size, ..shape },
                    wgpu::TextureUsages::TEXTURE_BINDING | usage,
                )
            })
            .collect();
        let views: Vec<_> = textures.iter().map(view).collect();
        let entries: Vec<_> = (0..4)
            .map(|binding| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(
                    &views[(binding as usize).min(views.len() - 1)],
                ),
            })
            .collect();
        Uploaded {
            shape,
            group: self
                .gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.texture_layout,
                    entries: &entries,
                }),
            textures,
            views,
            version: None,
            text: None,
            frame: 0,
        }
    }
}

fn draw_quad(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    [shared, textures]: [&wgpu::BindGroup; 2],
    slot: usize,
) {
    let offset = u32::try_from(slot * UNIFORM_STRIDE).unwrap_or(0);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, shared, &[offset]);
    pass.set_bind_group(1, textures, &[]);
    pass.draw(0..4, 0..1);
}

const SAME_SHAPE: wgpu::BlendState = wgpu::BlendState {
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    ..wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING
};

pub(crate) fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    (vertex, fragment): (&str, &str),
    format: wgpu::TextureFormat,
    blending: Option<(&wgpu::PipelineLayout, wgpu::BlendState)>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: blending.map(|(layout, _)| layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: blending.map(|(_, blend)| blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: if blending.is_some() {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

pub(crate) fn linear_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..wgpu::SamplerDescriptor::default()
    })
}

fn sample_target(device: &wgpu::Device) -> (wgpu::Texture, wgpu::Buffer) {
    let shape = Shape {
        size: (SAMPLE_SIDE, SAMPLE_SIDE),
        transparent: false,
        format: wgpu::TextureFormat::Rgba8Unorm,
    };
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sample"),
        size: u64::from(SAMPLE_SIDE) * u64::from(SAMPLE_SIDE) * 4,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    (texture(device, shape, usage), buffer)
}

fn uniform_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("layers"),
        size: (2 * MAX_LAYERS * UNIFORM_STRIDE) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn composed_target(device: &wgpu::Device, size: (u32, u32)) -> wgpu::Texture {
    let shape = Shape {
        size,
        transparent: false,
        format: COMPOSED,
    };
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC;
    texture(device, shape, usage)
}

fn uniform_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(size_of::<Uniforms>() as u64),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

fn backdrop(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    size: (u32, u32),
) -> (wgpu::Texture, wgpu::BindGroup, wgpu::TextureView) {
    let shape = Shape {
        size,
        transparent: false,
        format: COMPOSED,
    };
    let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    let texture = texture(device, shape, usage);
    let shown = view(&texture);
    let group = same_everywhere(device, layout, &shown);
    (texture, group, shown)
}

fn same_everywhere(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shown: &wgpu::TextureView,
) -> wgpu::BindGroup {
    let entries = [0, 1, 2, 3].map(|binding| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(shown),
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

static NEUTRAL: Cube = Cube {
    size: 0,
    colors: Vec::new(),
};

struct Shared {
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
}

fn uniform_group(gpu: &GpuHandle, shared: &Shared, cube: &Cube) -> wgpu::BindGroup {
    let side = u32::try_from(cube.size).unwrap_or(0).max(1);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cube"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: side,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if cube.size > 0 {
        let data: Vec<u8> = cube
            .colors
            .iter()
            .flat_map(|[red, green, blue]| [*red, *green, *blue, 1.0])
            .flat_map(|value| f16::from_f32(value).to_ne_bytes())
            .collect();
        gpu.queue.write_texture(
            texture.as_image_copy(),
            &data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 8),
                rows_per_image: Some(side),
            },
            texture.size(),
        );
    }
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &shared.layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &shared.uniforms,
                    offset: 0,
                    size: NonZeroU64::new(size_of::<Uniforms>() as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&shared.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&view(&texture)),
            },
        ],
    })
}

fn texture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entries = [0, 1, 2, 3].map(|binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    });
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

fn texture(device: &wgpu::Device, shape: Shape, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: shape.size.0,
            height: shape.size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: shape.format,
        usage,
        view_formats: &[],
    })
}

pub(crate) fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn write(queue: &wgpu::Queue, texture: &wgpu::Texture, data: &[u8], stride: usize) {
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: u32::try_from(stride).ok(),
            rows_per_image: None,
        },
        texture.size(),
    );
}

pub(crate) fn wait_for(gpu: &GpuHandle, buffer: &wgpu::Buffer) -> Result<(), RenderError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            if sender.send(result).is_err() {
                tracing::debug!("a rendered frame was no longer needed");
            }
        });
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    if let Ok(result) = receiver.recv() {
        result?;
    }
    Ok(())
}

pub(crate) fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    pass_over(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::BLACK))
}

pub(crate) fn pass_over<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..wgpu::RenderPassDescriptor::default()
    })
}

fn ten_bit(data: &[u8]) -> Vec<u8> {
    use std::sync::LazyLock;
    static TABLE: LazyLock<Vec<[u8; 2]>> = LazyLock::new(|| {
        (0_u16..1024)
            .map(|value| f16::from_f32(f32::from(value) / 1020.0).to_ne_bytes())
            .collect()
    });
    data.as_chunks::<2>()
        .0
        .iter()
        .flat_map(|sample| TABLE[usize::from(u16::from_le_bytes(*sample) & 1023)])
        .collect()
}

fn look(drawing: &Drawing<'_>) -> Uniforms {
    let tint = |[red, green, blue]: [f32; 3]| [red, green, blue, 0.0];
    let [first, second, third, fourth, last] = drawing.color.curve;
    let strength = drawing.grading.map_or(0.0, |grading| grading.strength);
    let is_shaped = drawing.color.is_shaped() || strength > 0.0;
    Uniforms {
        uv_x: [1.0, 0.0],
        uv_y: [0.0, 1.0],
        grade: [
            drawing.color.exposure,
            drawing.color.contrast,
            drawing.color.saturation,
            drawing.color.temperature,
        ],
        opacity: drawing.opacity,
        tone: [
            drawing.color.shadows,
            drawing.color.highlights,
            drawing.color.vignette,
            drawing.color.pixelate,
        ],
        key: [
            match drawing.color.key {
                KeyScreen::None => 0.0,
                KeyScreen::Green => 1.0,
                KeyScreen::Blue => 2.0,
            },
            drawing.color.key_strength,
            0.0,
            0.0,
        ],
        shadow_tint: tint(drawing.color.shadow_tint),
        midtone_tint: tint(drawing.color.midtone_tint),
        highlight_tint: tint(drawing.color.highlight_tint),
        curve: [first, second, third, fourth],
        shape: [last, f32::from(u8::from(is_shaped)), strength, 0.0],
        mask_place: drawing
            .mask
            .map_or([0.0; 4], |mask| [mask.x, mask.y, mask.width, mask.height]),
        mask_look: drawing.mask.map_or([0.0; 4], |mask| {
            let kind = match mask.shape {
                MaskShape::Rectangle => 1.0,
                MaskShape::Ellipse => 2.0,
            };
            [kind, mask.feather, f32::from(u8::from(mask.inverted)), 0.0]
        }),
        ..Uniforms::zeroed()
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay far below the f32 integer limit"
)]
const fn lengths(size: (u32, u32)) -> [f32; 2] {
    [size.0 as f32, size.1 as f32]
}

fn frame(shown: &Uniforms, canvas: [f32; 2]) -> Frame {
    let pixels = |[x, y]: [f32; 2]| [x * canvas[0] / 2.0, -y * canvas[1] / 2.0];
    let (across, down) = (pixels(shown.axis_x), pixels(shown.axis_y));
    let corner = pixels([shown.origin[0] + 1.0, shown.origin[1] - 1.0]);
    Frame {
        center: [
            corner[0] + f32::midpoint(across[0], down[0]),
            corner[1] + f32::midpoint(across[1], down[1]),
        ],
        half: [
            across[0].hypot(across[1]) / 2.0,
            down[0].hypot(down[1]) / 2.0,
        ],
        angle: across[1].atan2(across[0]),
        radius: 0.0,
    }
}

fn taken_from(planes: &Planes<'_>) -> ([f32; 2], [f32; 2], [f32; 2]) {
    let [width, height] = lengths(planes.size);
    let tallness = if planes.rotation_degrees % 180 == 0 {
        height / width
    } else {
        width / height
    };
    let place = |shown: [f32; 2]| {
        let [x, y] = planes
            .steady
            .map_or(shown, |view| view.source_of(shown, tallness));
        match planes.rotation_degrees {
            90 => [y, 1.0 - x],
            180 => [1.0 - x, 1.0 - y],
            270 => [1.0 - y, x],
            _ => [x, y],
        }
    };
    let origin = place([0.0, 0.0]);
    let from_origin = |[x, y]: [f32; 2]| [x - origin[0], y - origin[1]];
    (
        origin,
        from_origin(place([1.0, 0.0])),
        from_origin(place([0.0, 1.0])),
    )
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay far below the f32 integer limit"
)]
fn uniforms(drawing: &Drawing<'_>, canvas: (u32, u32)) -> Uniforms {
    let canvas = [canvas.0 as f32, canvas.1 as f32];
    let mut result = look(drawing);
    let (size, center) = match drawing.pixels {
        Pixels::Below => {
            result.origin = [-1.0, 1.0];
            result.axis_x = [2.0, 0.0];
            result.axis_y = [0.0, -2.0];
            return result;
        }
        Pixels::Nested | Pixels::Change(_) => (canvas, [canvas[0] / 2.0, canvas[1] / 2.0]),
        Pixels::Text(image) => (
            [image.width as f32, image.height as f32],
            [image.center_x as f32, image.center_y as f32],
        ),
        Pixels::Video(planes) => {
            let (width, height) = (planes.size.0 as f32, planes.size.1 as f32);
            (result.uv_origin, result.uv_x, result.uv_y) = taken_from(&planes);
            (result.red_weight, result.blue_weight) = match planes.matrix {
                Matrix::Bt601 => (0.299, 0.114),
                Matrix::Bt709 => (0.2126, 0.0722),
                Matrix::Bt2020 => (0.2627, 0.0593),
            };
            result.key[2] = f32::from(u8::from(planes.alpha.is_some()));
            result.transfer = match planes.transfer {
                TransferCurve::Sdr => 0.0,
                TransferCurve::Hlg => 1.0,
                TransferCurve::Pq => 2.0,
                TransferCurve::SLog3 => 3.0,
                TransferCurve::CLog3 => 4.0,
                TransferCurve::VLog => 5.0,
                TransferCurve::DLog => 6.0,
            };
            result.wide_gamut = f32::from(u8::from(planes.matrix == Matrix::Bt2020));
            result.full_range = f32::from(u8::from(planes.full_range));
            let shown = if planes.rotation_degrees % 180 == 0 {
                [width, height]
            } else {
                [height, width]
            };
            let ratios = (canvas[0] / shown[0], canvas[1] / shown[1]);
            let factor = match drawing.fit {
                Fit::Cover => ratios.0.max(ratios.1),
                Fit::Contain => ratios.0.min(ratios.1),
            };
            (
                shown.map(|length| length * factor),
                [canvas[0] / 2.0, canvas[1] / 2.0],
            )
        }
    };
    let (sin, cos) = drawing.rotation_degrees.to_radians().sin_cos();
    let across = [size[0] * drawing.scale * cos, size[0] * drawing.scale * sin];
    let down = [
        -size[1] * drawing.scale * sin,
        size[1] * drawing.scale * cos,
    ];
    let corner = [
        center[0] + drawing.x * canvas[0] - f32::midpoint(across[0], down[0]),
        center[1] + drawing.y * canvas[1] - f32::midpoint(across[1], down[1]),
    ];
    let direction = |vector: [f32; 2]| [vector[0] / canvas[0] * 2.0, -vector[1] / canvas[1] * 2.0];
    let top_left = direction(corner);
    result.origin = [top_left[0] - 1.0, top_left[1] + 1.0];
    result.axis_x = direction(across);
    result.axis_y = direction(down);
    result
}
