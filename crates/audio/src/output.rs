use crate::SAMPLE_RATE;
use arc_swap::ArcSwap;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{Duration, Instant};
use thiserror::Error;

const NANOS: i64 = 1_000_000_000;
const RETIRE_AFTER: Duration = Duration::from_millis(500);

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("there is no sound output device")]
    NoDevice,
    #[error("the sound output device could not be opened")]
    Device(#[from] cpal::Error),
    #[error("the sound output device has an unsupported format")]
    Format,
}

struct Shared {
    mix: ArcSwap<Vec<[f32; 2]>>,
    playing: AtomicBool,
    position: AtomicI64,
    seek_to: AtomicI64,
    anchor_wall: AtomicI64,
    anchor_position: AtomicI64,
    epoch: Instant,
}

impl Shared {
    fn now(&self) -> i64 {
        i64::try_from(self.epoch.elapsed().as_nanos()).unwrap_or(i64::MAX)
    }
}

pub struct AudioOutput {
    shared: Arc<Shared>,
    retired: Vec<(Instant, Arc<Vec<[f32; 2]>>)>,
    _stream: Option<cpal::Stream>,
}

const NO_SEEK: i64 = -1;

impl AudioOutput {
    pub fn open() -> Self {
        let shared = Arc::new(Shared {
            mix: ArcSwap::from_pointee(Vec::new()),
            playing: AtomicBool::new(false),
            position: AtomicI64::new(0),
            seek_to: AtomicI64::new(NO_SEEK),
            anchor_wall: AtomicI64::new(0),
            anchor_position: AtomicI64::new(0),
            epoch: Instant::now(),
        });
        let stream = start(&shared)
            .inspect_err(|error| tracing::warn!(%error, "playback continues without sound"))
            .ok();
        Self {
            shared,
            retired: Vec::new(),
            _stream: stream,
        }
    }

    pub fn set_mix(&mut self, mix: Vec<[f32; 2]>) {
        let old = self.shared.mix.swap(Arc::new(mix));
        self.retired.push((Instant::now(), old));
    }

    pub fn release_old_mixes(&mut self) {
        self.retired
            .retain(|(since, _)| since.elapsed() < RETIRE_AFTER);
    }

    pub fn set_playing(&self, playing: bool) {
        self.shared.anchor(self.position_ns(0), 0);
        self.shared.playing.store(playing, Ordering::Release);
    }

    pub fn seek_ns(&self, nanos: i64) {
        let frame = nanos.max(0) / (NANOS / 1000) * i64::from(SAMPLE_RATE) / 1000;
        self.shared.anchor(nanos.max(0), 0);
        self.shared.position.store(frame, Ordering::Release);
        self.shared.seek_to.store(frame, Ordering::Release);
    }

    pub fn position_ns(&self, ahead_ns: i64) -> i64 {
        let shared = &self.shared;
        let position = shared.anchor_position.load(Ordering::Acquire);
        if !shared.playing.load(Ordering::Acquire) {
            return position;
        }
        let elapsed = shared.now() - shared.anchor_wall.load(Ordering::Acquire);
        position + (elapsed + ahead_ns).max(0)
    }
}

impl Shared {
    fn anchor(&self, position: i64, delay: i64) {
        self.anchor_position.store(position, Ordering::Release);
        self.anchor_wall
            .store(self.now() + delay, Ordering::Release);
    }

    fn fill(&self, data: &mut [f32], channels: usize, latency: i64) {
        data.fill(0.0);
        let wanted = self.seek_to.swap(NO_SEEK, Ordering::AcqRel);
        let mut position = if wanted == NO_SEEK {
            self.position.load(Ordering::Acquire)
        } else {
            wanted
        };
        let nanos = position * (NANOS / 1000) / i64::from(SAMPLE_RATE) * 1000;
        if !self.playing.load(Ordering::Acquire) {
            self.position.store(position, Ordering::Release);
            return;
        }
        let measured = nanos - latency - self.now();
        let current =
            self.anchor_position.load(Ordering::Acquire) - self.anchor_wall.load(Ordering::Acquire);
        let drift = measured - current;
        let correction = if drift.abs() > NANOS / 25 {
            drift
        } else {
            drift / 10
        };
        self.anchor_position.fetch_add(correction, Ordering::AcqRel);
        let mix = self.mix.load();
        for frame in data.chunks_mut(channels) {
            let sample = usize::try_from(position)
                .ok()
                .and_then(|index| mix.get(index));
            if let Some(sample) = sample {
                for (output, value) in frame.iter_mut().zip(sample) {
                    *output = *value;
                }
            }
            position += 1;
        }
        if self.seek_to.load(Ordering::Acquire) == NO_SEEK {
            self.position.store(position, Ordering::Release);
        }
    }
}

fn start(shared: &Arc<Shared>) -> Result<cpal::Stream, OutputError> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(OutputError::NoDevice)?;
    let supported = device.default_output_config()?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(OutputError::Format);
    }
    let mut config: cpal::StreamConfig = supported.into();
    config.sample_rate = SAMPLE_RATE;
    let channels = usize::from(config.channels);
    let shared = Arc::clone(shared);
    let stream = device.build_output_stream(
        config,
        move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
            let timestamp = info.timestamp();
            let latency = timestamp
                .playback
                .saturating_duration_since(timestamp.callback);
            let latency = i64::try_from(latency.as_nanos()).unwrap_or(0);
            shared.fill(data, channels, latency);
        },
        |error| tracing::warn!(%error, "sound output failed"),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}
