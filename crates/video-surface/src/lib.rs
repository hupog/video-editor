use std::sync::Arc;
pub use wgpu::{DeviceLostReason, TextureView as Picture};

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

pub const SAMPLE_SIDE: u32 = 128;

#[derive(Clone, Debug)]
pub struct SurfaceSample {
    pub rgba: Vec<u8>,
    pub sequence: u64,
}

pub trait VideoSurface: Send + Sync {
    fn attach(&self, gpu: GpuHandle);
    fn latest_frame(&self) -> Option<SurfaceFrame>;
    fn watch_colors(&self, watching: bool);
    fn latest_sample(&self) -> Option<Arc<SurfaceSample>>;

    fn is_lost(&self) -> bool {
        false
    }
}
