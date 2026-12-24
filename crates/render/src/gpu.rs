use thiserror::Error;
use video_surface::GpuHandle;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("no compatible graphics adapter was found")]
    NoAdapter(#[from] wgpu::RequestAdapterError),
    #[error("the graphics device could not be opened")]
    NoDevice(#[from] wgpu::RequestDeviceError),
    #[error("the graphics device stopped responding")]
    Lost(#[from] wgpu::PollError),
    #[error("the rendered frame could not be read")]
    Unreadable(#[from] wgpu::BufferAsyncError),
}

pub fn headless_gpu() -> Result<GpuHandle, RenderError> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..wgpu::RequestAdapterOptions::default()
    }))?;
    let info = adapter.get_info();
    tracing::info!(name = info.name, backend = ?info.backend, "graphics adapter opened");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    Ok(GpuHandle { device, queue })
}
