#[derive(Clone, Debug)]
pub struct GpuHandle {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

#[derive(Clone, Debug)]
pub struct SurfaceFrame {
    pub view: wgpu::TextureView,
    pub size: (u32, u32),
    pub sequence: u64,
}

pub trait VideoSurface: Send + Sync {
    fn attach(&self, gpu: GpuHandle);
    fn latest_frame(&self) -> Option<SurfaceFrame>;
}
