use domain::Graphics;
use thiserror::Error;
use video_surface::GpuHandle;
use wgpu::{Adapter, Backends, DeviceType, Instance, InstanceDescriptor, PowerPreference};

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
    #[error("the picture is too large for the graphics card")]
    TooLarge,
}

fn adapter(only_software: bool) -> Result<Adapter, RenderError> {
    let instance = Instance::new(&InstanceDescriptor {
        backends: Backends::from_env().unwrap_or(Backends::PRIMARY),
        ..InstanceDescriptor::from_env_or_default()
    });
    let wanted = wgpu::RequestAdapterOptions {
        power_preference: PowerPreference::HighPerformance,
        force_fallback_adapter: only_software,
        ..wgpu::RequestAdapterOptions::default()
    };
    Ok(pollster::block_on(instance.request_adapter(&wanted))?)
}

fn open(only_software: bool) -> Result<GpuHandle, RenderError> {
    let adapter = adapter(only_software)?;
    let info = adapter.get_info();
    tracing::info!(name = info.name, backend = ?info.backend, "graphics adapter opened");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    Ok(GpuHandle { device, queue })
}

pub fn headless_gpu() -> Result<GpuHandle, RenderError> {
    open(false).or_else(|error| {
        tracing::warn!(%error, "the graphics card cannot be used, the processor is tried");
        open(true).map_err(|_| error)
    })
}

pub fn software_gpu() -> Result<GpuHandle, RenderError> {
    open(true)
}

pub fn graphics() -> Option<Graphics> {
    let info = adapter(false).ok()?.get_info();
    Some(Graphics {
        name: info.name,
        driver: [info.driver, info.driver_info].join(" ").trim().to_owned(),
        backend: format!("{:?}", info.backend),
        is_software: info.device_type == DeviceType::Cpu,
    })
}
