use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, mouse, wgpu};
use std::sync::Arc;
use video_surface::{GpuHandle, VideoSurface};

pub(crate) struct Monitor(pub(crate) Arc<dyn VideoSurface>);

impl<Message> shader::Program<Message> for Monitor {
    type State = ();
    type Primitive = Picture;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Picture {
        Picture(Arc::clone(&self.0))
    }
}

pub(crate) struct Picture(Arc<dyn VideoSurface>);

impl std::fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Picture")
    }
}

pub(crate) struct Pipeline {
    render: wgpu::RenderPipeline,
    fit: wgpu::Buffer,
    sampler: wgpu::Sampler,
    encode: f32,
    attached: bool,
    current: Option<(u64, wgpu::BindGroup)>,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("monitor.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("monitor"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Self {
            render: pipeline,
            fit: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
            encode: f32::from(u8::from(!format.is_srgb())),
            attached: false,
            current: None,
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay far below the f32 integer limit"
)]
pub(crate) fn fit(picture: (u32, u32), area: Rectangle) -> [f32; 2] {
    let picture = picture.0 as f32 / picture.1.max(1) as f32;
    let area = area.width / area.height.max(1.0);
    if picture > area {
        [1.0, area / picture]
    } else {
        [picture / area, 1.0]
    }
}

impl shader::Primitive for Picture {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _: &Viewport,
    ) {
        if !pipeline.attached {
            pipeline.attached = true;
            self.0.attach(GpuHandle {
                device: device.clone(),
                queue: queue.clone(),
            });
        }
        let Some(frame) = self.0.latest_frame() else {
            return;
        };
        let scale = fit(frame.size, *bounds);
        queue.write_buffer(
            &pipeline.fit,
            0,
            bytemuck::cast_slice(&[scale[0], scale[1], pipeline.encode, 0.0]),
        );
        if pipeline
            .current
            .as_ref()
            .is_some_and(|(sequence, _)| *sequence == frame.sequence)
        {
            return;
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.render.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pipeline.fit.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipeline.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&frame.view),
                },
            ],
        });
        pipeline.current = Some((frame.sequence, group));
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some((_, group)) = &pipeline.current {
            pass.set_pipeline(&pipeline.render);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..4, 0..1);
        }
        true
    }
}
