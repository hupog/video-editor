use crate::clock::{AudioShared, now_ns};
use anyhow::{Context, Result, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::Ordering;

const OUTPUT_GAIN: f32 = 0.02;

pub struct Output {
    pub sample_rate: u32,
    pub samples: Producer<[f32; 2]>,
    pub stream: cpal::Stream,
}

pub fn open(shared: Arc<AudioShared>) -> Result<Output> {
    let device = cpal::default_host()
        .default_output_device()
        .context("no audio output device")?;
    let supported = device.default_output_config()?;
    ensure!(
        supported.sample_format() == cpal::SampleFormat::F32,
        "expected f32 output"
    );
    let config: cpal::StreamConfig = supported.into();
    println!("audio: {config:?}");
    let sample_rate = config.sample_rate;
    let channels = usize::from(config.channels);
    let (samples, consumer) = RingBuffer::new(sample_rate as usize);
    let mut callback = Callback {
        shared,
        consumer,
        generation: 0,
        played: 0,
        sample_rate,
        channels,
    };
    let stream = device.build_output_stream(
        config,
        move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
            let timestamp = info.timestamp();
            let latency = timestamp
                .playback
                .saturating_duration_since(timestamp.callback);
            callback.fill(data, i64::try_from(latency.as_nanos()).unwrap_or(0));
        },
        |error| eprintln!("audio: {error}"),
        None,
    )?;
    stream.play()?;
    Ok(Output {
        sample_rate,
        samples,
        stream,
    })
}

struct Callback {
    shared: Arc<AudioShared>,
    consumer: Consumer<[f32; 2]>,
    generation: u64,
    played: i64,
    sample_rate: u32,
    channels: usize,
}

impl Callback {
    fn fill(&mut self, data: &mut [f32], latency_ns: i64) {
        let flushing = self.shared.flushing_generation.load(Ordering::Acquire);
        if flushing != self.generation {
            while self.consumer.pop().is_ok() {}
            self.generation = flushing;
            self.played = 0;
            self.shared.reset_clock();
            self.shared
                .flushed_generation
                .store(flushing, Ordering::Release);
        }
        let stale = self.shared.requested_generation.load(Ordering::Acquire) != self.generation;
        if stale || !self.shared.video_ready.load(Ordering::Acquire) {
            data.fill(0.0);
            return;
        }
        if !self.consumer.is_empty() {
            let media = self.shared.base_pts_ns.load(Ordering::Acquire)
                + self.played * 1_000_000_000 / i64::from(self.sample_rate);
            self.shared.observe(media, now_ns() + latency_ns);
        }
        let started = self.played > 0;
        let mut starved = false;
        for frame in data.chunks_mut(self.channels) {
            frame.fill(0.0);
            if let Ok(sample) = self.consumer.pop() {
                self.played += 1;
                for (out, value) in frame.iter_mut().zip(sample) {
                    *out = value * OUTPUT_GAIN;
                }
            } else {
                starved = true;
            }
        }
        self.shared.callbacks.fetch_add(1, Ordering::Relaxed);
        if starved && started {
            self.shared
                .last_underrun_ns
                .store(now_ns(), Ordering::Relaxed);
            self.shared.underruns.fetch_add(1, Ordering::Relaxed);
        }
    }
}
