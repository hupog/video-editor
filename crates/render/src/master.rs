use crate::compositor::{begin, linear_sampler, pipeline, view, wait_for};
use crate::gpu::RenderError;
use crate::light::Light;
use video_surface::GpuHandle;

const SHADER: &str = concat!(
    include_str!("compositor.wgsl"),
    "\n",
    include_str!("master.wgsl")
);
const PIXEL_BYTES: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MasterKind {
    TenBitSignal,
    Hlg,
    Pq,
    Colors,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MasterFrame {
    pub pixels: Vec<[u16; 4]>,
}

pub struct Master {
    gpu: GpuHandle,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    target: wgpu::Texture,
    buffer: wgpu::Buffer,
    size: (u32, u32),
    stride: u32,
}

impl Master {
    pub fn new(gpu: GpuHandle, size: (u32, u32), kind: MasterKind) -> Result<Self, RenderError> {
        let device = &gpu.device;
        let stride = (size.0 * PIXEL_BYTES).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = u64::from(stride) * u64::from(size.1);
        if bytes > device.limits().max_buffer_size {
            return Err(RenderError::TooLarge);
        }
        let (fragment, light) = match kind {
            MasterKind::TenBitSignal => ("ten_bit_signal", Light::White),
            MasterKind::Hlg => ("hlg_signal", Light::Highlights),
            MasterKind::Pq => ("pq_signal", Light::Highlights),
            MasterKind::Colors => ("colors", Light::White),
        };
        let shader = light.shader(device, "master", SHADER);
        let format = wgpu::TextureFormat::Rgba16Uint;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("master"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("master"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            pipeline: pipeline(device, &shader, ("screen", fragment), format, None),
            sampler: linear_sampler(device),
            target,
            buffer,
            size,
            stride,
            gpu,
        })
    }

    pub fn read(&self, composed: &wgpu::TextureView) -> Result<MasterFrame, RenderError> {
        let device = &self.gpu.device;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(composed),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let target = view(&self.target);
        let mut pass = begin(&mut encoder, &target);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        self.gpu.queue.submit([encoder.finish()]);
        wait_for(&self.gpu, &self.buffer)?;
        let mapped = self.buffer.slice(..).get_mapped_range();
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let mut pixels = Vec::with_capacity(width * height);
        for row in mapped.chunks_exact(self.stride as usize) {
            pixels.extend_from_slice(bytemuck::cast_slice(&row[..width * PIXEL_BYTES as usize]));
        }
        drop(mapped);
        self.buffer.unmap();
        Ok(MasterFrame { pixels })
    }
}
