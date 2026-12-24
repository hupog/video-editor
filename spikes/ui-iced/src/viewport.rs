use crate::surface::{SurfaceFrame, VideoSurface};
use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, mouse, wgpu};
use std::sync::Arc;

pub struct VideoViewport(pub Arc<VideoSurface>);

impl<Message> shader::Program<Message> for VideoViewport {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, (): &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Primitive {
        Primitive(Arc::clone(&self.0))
    }
}

pub struct Primitive(Arc<VideoSurface>);

impl std::fmt::Debug for Primitive {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("VideoPrimitive")
    }
}

pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    fit: wgpu::Buffer,
    sampler: wgpu::Sampler,
    current: Option<(u64, wgpu::BindGroup)>,
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        println!("surface format: {format:?}");
        let shader = device.create_shader_module(wgpu::include_wgsl!("present.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("present"),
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
            pipeline,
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
            current: None,
        }
    }
}

impl Pipeline {
    fn bind(&mut self, device: &wgpu::Device, frame: &SurfaceFrame) {
        if self
            .current
            .as_ref()
            .is_some_and(|(sequence, _)| *sequence == frame.sequence)
        {
            return;
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.fit.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&frame.view),
                },
            ],
        });
        self.current = Some((frame.sequence, group));
    }
}

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        self.0.attach(device, queue);
        let Some(frame) = self.0.latest() else {
            return;
        };
        let picture = frame.size.0 as f32 / frame.size.1 as f32;
        let area = bounds.width / bounds.height.max(1.0);
        let scale = if picture > area {
            [1.0, area / picture]
        } else {
            [picture / area, 1.0]
        };
        queue.write_buffer(
            &pipeline.fit,
            0,
            bytemuck::cast_slice(&[scale[0], scale[1], 0.0, 0.0]),
        );
        pipeline.bind(device, &frame);
        self.0.mark_shown(&frame);
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some((_, group)) = &pipeline.current {
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..4, 0..1);
        }
        true
    }
}
