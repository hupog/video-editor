use crate::effects::{ActiveEffect, LEVELS, Plan, Spot, StepData};
use crate::grades::TABLE_SIZE;
use std::collections::HashMap;
use std::num::NonZeroU64;
use video_surface::GpuHandle;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const STRIDE: usize = 256;
const KEPT_CURVES: usize = 64;

pub(crate) struct Passes {
    gpu: GpuHandle,
    data_layout: wgpu::BindGroupLayout,
    pictures_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    effect: wgpu::RenderPipeline,
    graded: wgpu::RenderPipeline,
    curves: HashMap<u64, wgpu::TextureView>,
    between: wgpu::RenderPipeline,
    placed: wgpu::RenderPipeline,
    blended: wgpu::RenderPipeline,
    full: [wgpu::TextureView; 2],
    small: Vec<[wgpu::TextureView; 2]>,
    data: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    queued: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Work {
    Effect,
    Graded,
    Between,
    Placed,
    Blended,
}

impl Passes {
    pub(crate) fn new(gpu: GpuHandle, size: (u32, u32)) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("effects"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("passes.wgsl"),
                    include_str!("effects.wgsl"),
                    include_str!("transitions.wgsl"),
                    include_str!("grades.wgsl")
                )
                .into(),
            ),
        });
        let data_layout = data_layout(device);
        let pictures_layout = pictures_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            bind_group_layouts: &[&data_layout, &pictures_layout],
            ..wgpu::PipelineLayoutDescriptor::default()
        });
        let pipeline = |entry, blend| pipeline(device, &shader, entry, &layout, blend);
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let target = |level: usize| {
            let shorter = |length: u32| (length >> level).max(1);
            [0, 1].map(|_| target(device, (shorter(size.0), shorter(size.1))))
        };
        Self {
            effect: pipeline("effect", None),
            graded: pipeline("graded", None),
            curves: HashMap::new(),
            between: pipeline("between", None),
            placed: pipeline("placed", Some(over)),
            blended: pipeline("blended", None),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
            full: target(0),
            small: (1..=LEVELS).map(target).collect(),
            data: None,
            queued: Vec::new(),
            data_layout,
            pictures_layout,
            gpu,
        }
    }

    pub(crate) fn keep_curves(&mut self, effects: &[ActiveEffect]) {
        for effect in effects {
            let ActiveEffect::Graded(step) = effect else {
                continue;
            };
            let Some(mark) = step.curves().filter(|_| step.is_seen()) else {
                continue;
            };
            if !self.curves.contains_key(&mark) {
                self.curves.insert(mark, self.table(&step.table()));
            }
        }
    }

    pub(crate) fn forget_old_curves(&mut self) {
        if self.curves.len() > KEPT_CURVES {
            self.curves.clear();
        }
    }

    fn table(&self, data: &[u8]) -> wgpu::TextureView {
        let (width, height) = TABLE_SIZE;
        let table = target(&self.gpu.device, TABLE_SIZE);
        self.gpu.queue.write_texture(
            table.texture().as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 8),
                rows_per_image: Some(height),
            },
            table.texture().size(),
        );
        table
    }

    pub(crate) fn queue(&mut self, data: &[u8]) -> u32 {
        let offset = self.queued.len();
        self.queued.extend_from_slice(data);
        self.queued.resize(offset + STRIDE, 0);
        u32::try_from(offset).unwrap_or(0)
    }

    pub(crate) fn send(&mut self) {
        let size = self.queued.len() as u64;
        if self
            .data
            .as_ref()
            .is_none_or(|(kept, _)| kept.size() < size)
        {
            self.data = Some(self.room(size.next_power_of_two()));
        }
        if let Some((buffer, _)) = &self.data {
            self.gpu.queue.write_buffer(buffer, 0, &self.queued);
        }
        self.queued.clear();
    }

    fn room(&self, size: u64) -> (wgpu::Buffer, wgpu::BindGroup) {
        let device = &self.gpu.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effects"),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.data_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: NonZeroU64::new(STRIDE as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        (buffer, group)
    }

    pub(crate) fn picture(&self, spot: Spot) -> &wgpu::TextureView {
        match spot {
            Spot::Full(side) => &self.full[side],
            Spot::Small { level, side } => &self.small[level - 1][side],
            Spot::Curves(mark) => self.curves.get(&mark).unwrap_or(&self.full[1]),
        }
    }

    pub(crate) fn run(&self, encoder: &mut wgpu::CommandEncoder, plan: &Plan, first: u32) {
        for (index, step) in (0_u32..).zip(&plan.steps) {
            let offset = first + index * u32::try_from(STRIDE).unwrap_or(0);
            let pictures = [self.picture(step.from), self.picture(step.soft)];
            let to = self.picture(step.to);
            let work = match step.data {
                StepData::Effect(_) => Work::Effect,
                StepData::Grade(_) => Work::Graded,
            };
            self.draw(encoder, work, pictures, to, offset);
        }
    }

    pub(crate) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        work: Work,
        [source, soft]: [&wgpu::TextureView; 2],
        target: &wgpu::TextureView,
        offset: u32,
    ) {
        let Some((_, data)) = &self.data else {
            return;
        };
        let pictures = [source, soft].map(wgpu::BindingResource::TextureView);
        let entries: Vec<_> = (0..)
            .zip(pictures)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let pictures = self
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.pictures_layout,
                entries: &entries,
            });
        let (pipeline, load) = match work {
            Work::Effect => (&self.effect, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
            Work::Graded => (&self.graded, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
            Work::Between => (&self.between, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
            Work::Placed => (&self.placed, wgpu::LoadOp::Load),
            Work::Blended => (&self.blended, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
        };
        let mut pass = crate::compositor::pass_over(encoder, target, load);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, data, &[offset]);
        pass.set_bind_group(1, &pictures, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn target(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("effects"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn data_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(STRIDE as u64),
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

fn pictures_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entries = [0, 1].map(|binding| wgpu::BindGroupLayoutEntry {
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

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    entry: &str,
    layout: &wgpu::PipelineLayout,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("screen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
