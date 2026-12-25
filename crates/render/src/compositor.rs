use crate::gpu::RenderError;
use crate::text::TextImage;
use bytemuck::{Pod, Zeroable};
use domain::{ClipId, ColorAdjust, Fit, KeyScreen};
use half::f16;
use std::collections::HashMap;
use std::num::NonZeroU64;
use video_surface::GpuHandle;

const MAX_LAYERS: usize = 64;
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
}

#[derive(Clone, Copy, Debug)]
pub enum Pixels<'a> {
    Video(Planes<'a>),
    Text(&'a TextImage),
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
    group: wgpu::BindGroup,
    version: Option<i64>,
}

pub struct Compositor {
    gpu: GpuHandle,
    size: (u32, u32),
    video: wgpu::RenderPipeline,
    text: wgpu::RenderPipeline,
    luma: wgpu::RenderPipeline,
    chroma: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
    composed: wgpu::TextureView,
    luma_group: wgpu::BindGroup,
    chroma_group: wgpu::BindGroup,
    planes: [wgpu::Texture; 2],
    readback: wgpu::Buffer,
    stride: u32,
    uploads: HashMap<ClipId, Uploaded>,
}

impl Compositor {
    pub fn new(gpu: GpuHandle, size: (u32, u32)) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("compositor.wgsl"));
        let uniform_layout = uniform_layout(device);
        let texture_layout = texture_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            bind_group_layouts: &[&uniform_layout, &texture_layout],
            ..wgpu::PipelineLayoutDescriptor::default()
        });
        let pass = |vertex, fragment, format, layout| {
            pipeline(device, &shader, (vertex, fragment), format, layout)
        };
        let video = pass("quad", "video", COMPOSED, Some(&layout));
        let text = pass("quad", "pixels", COMPOSED, Some(&layout));
        let luma = pass("screen", "luma", wgpu::TextureFormat::R8Unorm, None);
        let chroma = pass("screen", "chroma", wgpu::TextureFormat::Rg8Unorm, None);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("layers"),
            size: (MAX_LAYERS * UNIFORM_STRIDE) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_group = uniform_group(device, &uniform_layout, &uniforms, &sampler);
        let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let composed = view(&texture(
            device,
            Shape {
                size,
                transparent: false,
                format: COMPOSED,
            },
            target | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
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
            size,
            video,
            text,
            luma,
            chroma,
            texture_layout,
            uniforms,
            uniform_group,
            composed,
            planes,
            readback,
            stride,
            uploads: HashMap::new(),
            gpu,
        }
    }

    pub const fn composed(&self) -> &wgpu::TextureView {
        &self.composed
    }

    pub fn compose(&mut self, drawings: &[Drawing<'_>]) {
        let mut encoder = self.encoder();
        self.draw(&mut encoder, drawings);
        self.gpu.queue.submit([encoder.finish()]);
    }

    pub fn render(&mut self, drawings: &[Drawing<'_>]) -> Result<Nv12Frame, RenderError> {
        let mut encoder = self.encoder();
        self.draw(&mut encoder, drawings);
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
        let (sender, receiver) = std::sync::mpsc::channel();
        self.readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if sender.send(result).is_err() {
                    tracing::debug!("a rendered frame was no longer needed");
                }
            });
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        if let Ok(result) = receiver.recv() {
            result?;
        }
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

    fn draw(&mut self, encoder: &mut wgpu::CommandEncoder, drawings: &[Drawing<'_>]) {
        let drawings = &drawings[..drawings.len().min(MAX_LAYERS)];
        self.uploads
            .retain(|clip, _| drawings.iter().any(|drawing| drawing.clip == *clip));
        for (index, drawing) in drawings.iter().enumerate() {
            self.upload(drawing);
            self.gpu.queue.write_buffer(
                &self.uniforms,
                (index * UNIFORM_STRIDE) as u64,
                bytemuck::bytes_of(&uniforms(drawing, self.size)),
            );
        }
        let mut pass = begin(encoder, &self.composed);
        for (offset, drawing) in (0_u32..).step_by(UNIFORM_STRIDE).zip(drawings) {
            let Some(uploaded) = self.uploads.get(&drawing.clip) else {
                continue;
            };
            pass.set_pipeline(match drawing.pixels {
                Pixels::Video(_) => &self.video,
                Pixels::Text(_) => &self.text,
            });
            pass.set_bind_group(0, &self.uniform_group, &[offset]);
            pass.set_bind_group(1, &uploaded.group, &[]);
            pass.draw(0..4, 0..1);
        }
    }

    fn upload(&mut self, drawing: &Drawing<'_>) {
        let (shape, version) = match drawing.pixels {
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
        let fits = self
            .uploads
            .get(&drawing.clip)
            .is_some_and(|uploaded| uploaded.shape == shape);
        if !fits {
            let created = self.allocate(shape);
            self.uploads.insert(drawing.clip, created);
        }
        let Some(uploaded) = self.uploads.get_mut(&drawing.clip) else {
            return;
        };
        if version.is_some() && uploaded.version == version {
            return;
        }
        uploaded.version = version;
        match drawing.pixels {
            Pixels::Text(image) => write(
                &self.gpu.queue,
                &uploaded.textures[0],
                &image.pixels,
                image.width as usize * 4,
            ),
            Pixels::Video(planes) => {
                let layers = planes.data.into_iter().zip(planes.strides);
                for (texture, (data, stride)) in
                    uploaded.textures.iter().zip(layers.chain(planes.alpha))
                {
                    match planes.depth {
                        SampleDepth::Eight => write(&self.gpu.queue, texture, data, stride),
                        SampleDepth::Ten => {
                            write(&self.gpu.queue, texture, &ten_bit(data), stride);
                        }
                    }
                }
            }
        }
    }

    fn allocate(&self, shape: Shape) -> Uploaded {
        let (width, height) = shape.size;
        let sizes = if shape.format == wgpu::TextureFormat::Rgba8Unorm {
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
                    wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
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
            version: None,
        }
    }
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    (vertex, fragment): (&str, &str),
    format: wgpu::TextureFormat,
    blended_layout: Option<&wgpu::PipelineLayout>,
) -> wgpu::RenderPipeline {
    let blended = blended_layout.is_some();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: blended_layout,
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
                blend: blended.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: if blended {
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

fn uniform_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniforms,
                    offset: 0,
                    size: NonZeroU64::new(size_of::<Uniforms>() as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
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

fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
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

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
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

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay far below the f32 integer limit"
)]
fn uniforms(drawing: &Drawing<'_>, canvas: (u32, u32)) -> Uniforms {
    let canvas = [canvas.0 as f32, canvas.1 as f32];
    let mut result = Uniforms {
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
            0.0,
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
        ..Uniforms::zeroed()
    };
    let (size, center) = match drawing.pixels {
        Pixels::Text(image) => (
            [image.width as f32, image.height as f32],
            [canvas[0] / 2.0, image.center_y as f32],
        ),
        Pixels::Video(planes) => {
            let (width, height) = (planes.size.0 as f32, planes.size.1 as f32);
            (result.uv_origin, result.uv_x, result.uv_y) = match planes.rotation_degrees {
                90 => ([0.0, 1.0], [0.0, -1.0], [1.0, 0.0]),
                180 => ([1.0, 1.0], [-1.0, 0.0], [0.0, -1.0]),
                270 => ([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]),
                _ => ([0.0, 0.0], [1.0, 0.0], [0.0, 1.0]),
            };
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
