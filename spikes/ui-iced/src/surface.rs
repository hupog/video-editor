use crate::clock::{AudioShared, now_ns};
use crate::decode::DecodedFrame;
use crate::metrics::Metrics;
use crate::title;
use iced::wgpu;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const RING: usize = 3;

#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

#[derive(Clone)]
pub struct SurfaceFrame {
    pub view: wgpu::TextureView,
    pub size: (u32, u32),
    pub sequence: u64,
    pub generation: u64,
    pub pts_ns: i64,
}

pub struct VideoSurface {
    gpu: Mutex<Option<Gpu>>,
    attached: Condvar,
    latest: Mutex<Option<SurfaceFrame>>,
    shown_sequence: AtomicU64,
    shown_generation: AtomicU64,
    pub seek_requested_ns: AtomicI64,
    pub refresh_ns: AtomicI64,
    pub audio: Arc<AudioShared>,
    pub metrics: Arc<Metrics>,
}

impl VideoSurface {
    pub fn new(audio: Arc<AudioShared>, metrics: Arc<Metrics>) -> Self {
        Self {
            gpu: Mutex::new(None),
            attached: Condvar::new(),
            latest: Mutex::new(None),
            shown_sequence: AtomicU64::new(0),
            shown_generation: AtomicU64::new(0),
            seek_requested_ns: AtomicI64::new(0),
            refresh_ns: AtomicI64::new(16_666_667),
            audio,
            metrics,
        }
    }

    pub fn attach(&self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Ok(mut gpu) = self.gpu.lock()
            && gpu.is_none()
        {
            *gpu = Some(Gpu {
                device: device.clone(),
                queue: queue.clone(),
            });
            self.attached.notify_all();
        }
    }

    pub fn latest(&self) -> Option<SurfaceFrame> {
        self.latest.lock().ok()?.clone()
    }

    pub fn mark_shown(&self, frame: &SurfaceFrame) {
        if self.shown_sequence.swap(frame.sequence, Ordering::AcqRel) == frame.sequence {
            return;
        }
        let present = now_ns() + self.refresh_ns.load(Ordering::Relaxed);
        let offset = self
            .audio
            .media_time_at(present)
            .map(|media| (media - frame.pts_ns) as f64 / 1e6);
        self.metrics.video_frame(frame.pts_ns, offset);
        if self
            .shown_generation
            .swap(frame.generation, Ordering::AcqRel)
            != frame.generation
        {
            let requested = self.seek_requested_ns.load(Ordering::Acquire);
            self.metrics
                .seek_recovered((present - requested) as f64 / 1e6);
        }
    }

    fn wait_for_gpu(&self) -> Option<Gpu> {
        let mut guard = self.gpu.lock().ok()?;
        while guard.is_none() {
            guard = self.attached.wait(guard).ok()?;
        }
        guard.clone()
    }

    pub fn compose_forever(
        &self,
        frames: &Receiver<DecodedFrame>,
        extras: Vec<Receiver<DecodedFrame>>,
    ) {
        let Some(gpu) = self.wait_for_gpu() else {
            return;
        };
        let mut compositor: Option<Compositor> = None;
        let mut sequence = 0;
        let mut generation = None;
        let mut layers: Vec<Layer> = extras.into_iter().map(Layer::new).collect();
        while let Ok(mut frame) = frames.recv() {
            loop {
                if frame.generation != self.audio.requested_generation.load(Ordering::Acquire) {
                    break;
                }
                let refresh = self.refresh_ns.load(Ordering::Relaxed);
                let first = generation != Some(frame.generation);
                let early = match self.audio.media_time_at(now_ns() + refresh) {
                    _ if first => 0,
                    Some(media) => frame.pts_ns - media,
                    None => {
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                };
                if early > 0 {
                    std::thread::sleep(Duration::from_nanos(early.min(2_000_000) as u64));
                    continue;
                }
                if early < -34_000_000
                    && let Ok(newer) = frames.try_recv()
                {
                    frame = newer;
                    continue;
                }
                let started = now_ns();
                let size = (frame.picture.width(), frame.picture.height());
                let compositor =
                    compositor.get_or_insert_with(|| Compositor::new(gpu.clone(), size));
                sequence += 1;
                for layer in &mut layers {
                    let on_time = layer.advance(&gpu, &compositor.plain, frame.pts_ns);
                    self.metrics.layer(on_time);
                }
                let view = compositor.compose(&frame, &layers, sequence as usize % RING);
                self.metrics.compose((now_ns() - started) as f64 / 1e6);
                if let Ok(mut latest) = self.latest.lock() {
                    *latest = Some(SurfaceFrame {
                        view,
                        size,
                        sequence,
                        generation: frame.generation,
                        pts_ns: frame.pts_ns,
                    });
                }
                generation = Some(frame.generation);
                self.audio.video_ready.store(true, Ordering::Release);
                break;
            }
        }
    }
}

struct Layer {
    frames: Receiver<DecodedFrame>,
    next: Option<DecodedFrame>,
    picture: Option<([wgpu::Texture; 3], wgpu::BindGroup)>,
}

impl Layer {
    fn new(frames: Receiver<DecodedFrame>) -> Self {
        Self {
            frames,
            next: None,
            picture: None,
        }
    }

    fn advance(&mut self, gpu: &Gpu, pipeline: &wgpu::RenderPipeline, target_ns: i64) -> bool {
        let half_frame = 17_000_000;
        let mut chosen = None;
        loop {
            if self.next.is_none() {
                self.next = self.frames.try_recv().ok();
            }
            match &self.next {
                Some(frame) if frame.pts_ns <= target_ns + half_frame => chosen = self.next.take(),
                _ => break,
            }
        }
        let Some(frame) = chosen else {
            return false;
        };
        let size = (frame.picture.width(), frame.picture.height());
        let (planes, _) = self
            .picture
            .get_or_insert_with(|| layer_textures(gpu, pipeline, size));
        for (index, plane) in planes.iter().enumerate() {
            upload(
                &gpu.queue,
                plane,
                frame.picture.data(index),
                frame.picture.stride(index),
            );
        }
        (frame.pts_ns - target_ns).abs() <= half_frame
    }
}

fn plane_textures(device: &wgpu::Device, size: (u32, u32)) -> [wgpu::Texture; 3] {
    let half = (size.0 / 2, size.1 / 2);
    [size, half, half].map(|plane| {
        texture(
            device,
            plane,
            wgpu::TextureFormat::R8Unorm,
            wgpu::TextureUsages::COPY_DST,
        )
    })
}

fn texture_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    textures: &[&wgpu::Texture],
) -> wgpu::BindGroup {
    let views: Vec<_> = textures.iter().map(|texture| view(texture)).collect();
    let entries: Vec<_> = (0_u32..)
        .zip(&views)
        .map(|(binding, view)| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

fn layer_textures(
    gpu: &Gpu,
    pipeline: &wgpu::RenderPipeline,
    size: (u32, u32),
) -> ([wgpu::Texture; 3], wgpu::BindGroup) {
    let planes = plane_textures(&gpu.device, size);
    let group = texture_group(
        &gpu.device,
        &pipeline.get_bind_group_layout(1),
        &planes.each_ref(),
    );
    (planes, group)
}

struct Compositor {
    plain: wgpu::RenderPipeline,
    plain_globals: wgpu::BindGroup,
    gpu: Gpu,
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::BindGroup,
    layers: wgpu::BindGroup,
    planes: [wgpu::Texture; 3],
    targets: Vec<wgpu::Texture>,
}

fn texture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn upload(queue: &wgpu::Queue, texture: &wgpu::Texture, data: &[u8], bytes_per_row: usize) {
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: u32::try_from(bytes_per_row).ok(),
            rows_per_image: None,
        },
        texture.size(),
    );
}

fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Compositor {
    fn new(gpu: Gpu, size: (u32, u32)) -> Self {
        let device = &gpu.device;
        let planes = plane_textures(device, size);
        let title = texture(
            device,
            size,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureUsages::COPY_DST,
        );
        let pixels = title::rasterize("¡Acción, ñandú! Prueba de subtítulos", size.0, size.1);
        upload(&gpu.queue, &title, &pixels, size.0 as usize * 4);
        let targets = (0..RING)
            .map(|_| {
                texture(
                    device,
                    size,
                    wgpu::TextureFormat::Rgba8UnormSrgb,
                    wgpu::TextureUsages::RENDER_ATTACHMENT,
                )
            })
            .collect();
        let shader = device.create_shader_module(wgpu::include_wgsl!("compose.wgsl"));
        let pipeline_for = |entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let pipeline = pipeline_for("fragment");
        let plain = pipeline_for("plain");
        let params: [f32; 8] = [0.1, 1.05, 1.1, 0.03, 0.66, 0.05, 0.3, 0.3];
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&uniforms, 0, bytemuck::cast_slice(&params));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let globals = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let plain_globals = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &plain.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            }],
        });
        let layers = texture_group(
            device,
            &pipeline.get_bind_group_layout(1),
            &[&planes[0], &planes[1], &planes[2], &title],
        );
        Self {
            plain,
            plain_globals,
            gpu,
            pipeline,
            globals,
            layers,
            planes,
            targets,
        }
    }

    fn compose(&self, frame: &DecodedFrame, extras: &[Layer], slot: usize) -> wgpu::TextureView {
        for (index, plane) in self.planes.iter().enumerate() {
            upload(
                &self.gpu.queue,
                plane,
                frame.picture.data(index),
                frame.picture.stride(index),
            );
        }
        let target = view(&self.targets[slot]);
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("compose"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..wgpu::RenderPassDescriptor::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.globals, &[]);
            pass.set_bind_group(1, &self.layers, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.plain);
            pass.set_bind_group(0, &self.plain_globals, &[]);
            let size = target.texture().size();
            let (width, height) = (size.width as f32, size.height as f32);
            for (index, extra) in extras.iter().enumerate() {
                if let Some((_, group)) = &extra.picture {
                    let x = width * (0.03 + 0.32 * index as f32);
                    pass.set_viewport(x, height * 0.45, width * 0.3, height * 0.3, 0.0, 1.0);
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(0..3, 0..1);
                }
            }
        }
        self.gpu.queue.submit([encoder.finish()]);
        target
    }
}
