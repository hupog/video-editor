use crate::SAMPLE_RATE;
use crate::levels::{Peak, SoundBlock};
use arc_swap::ArcSwap;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use domain::TrackId;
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

pub const SOUND_BLOCK: usize = 12_000;

#[derive(Default)]
struct Ready {
    first: usize,
    blocks: Vec<Arc<SoundBlock>>,
}

impl Ready {
    fn block(&self, frame: usize) -> Option<&SoundBlock> {
        let block = (frame / SOUND_BLOCK).checked_sub(self.first)?;
        self.blocks.get(block).map(Arc::as_ref)
    }

    fn sample(&self, frame: usize) -> Option<&[f32; 2]> {
        self.block(frame)?.samples.get(frame % SOUND_BLOCK)
    }
}

struct Shared {
    ready: ArcSwap<Ready>,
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
    _stream: Option<cpal::Stream>,
}

const NO_SEEK: i64 = -1;

impl AudioOutput {
    pub fn open() -> Self {
        let shared = Arc::new(Shared::new());
        let stream = start(&shared)
            .inspect_err(|error| tracing::warn!(%error, "playback continues without sound"))
            .ok();
        Self {
            shared,
            _stream: stream,
        }
    }

    pub fn feed(&self) -> SoundFeed {
        SoundFeed {
            shared: Arc::clone(&self.shared),
            retired: Vec::new(),
        }
    }

    pub fn ready_sample(&self) -> Option<[f32; 2]> {
        let position = self.shared.position.load(Ordering::Acquire);
        let frame = usize::try_from(position).ok()?;
        self.shared.ready.load().sample(frame).copied()
    }

    pub fn levels(&self) -> Option<(Vec<(TrackId, Peak)>, Peak)> {
        if !self.shared.playing.load(Ordering::Acquire) {
            return None;
        }
        let heard = self.position_ns(0) / (NANOS / 1000) * i64::from(SAMPLE_RATE) / 1000;
        let frame = usize::try_from(heard).ok()?;
        let ready = self.shared.ready.load();
        Some(ready.block(frame)?.levels.at(frame % SOUND_BLOCK))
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

pub struct SoundFeed {
    shared: Arc<Shared>,
    retired: Vec<(Instant, Arc<Ready>)>,
}

impl SoundFeed {
    pub fn block(&self) -> usize {
        let wanted = self.shared.seek_to.load(Ordering::Acquire);
        let position = if wanted == NO_SEEK {
            self.shared.position.load(Ordering::Acquire)
        } else {
            wanted
        };
        usize::try_from(position).unwrap_or(0) / SOUND_BLOCK
    }

    pub fn publish(&mut self, first: usize, blocks: Vec<Arc<SoundBlock>>) {
        let old = self.shared.ready.swap(Arc::new(Ready { first, blocks }));
        self.retired.push((Instant::now(), old));
        self.release_old();
    }

    pub fn release_old(&mut self) {
        self.retired
            .retain(|(since, _)| since.elapsed() < RETIRE_AFTER);
    }
}

impl Shared {
    fn new() -> Self {
        Self {
            ready: ArcSwap::default(),
            playing: AtomicBool::new(false),
            position: AtomicI64::new(0),
            seek_to: AtomicI64::new(NO_SEEK),
            anchor_wall: AtomicI64::new(0),
            anchor_position: AtomicI64::new(0),
            epoch: Instant::now(),
        }
    }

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
        let ready = self.ready.load();
        for frame in data.chunks_mut(channels) {
            let sample = usize::try_from(position)
                .ok()
                .and_then(|index| ready.sample(index));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockLevels, LEVEL_WINDOW};

    #[test]
    fn the_callback_plays_the_published_blocks_and_silence_around_them() {
        let output = AudioOutput {
            shared: Arc::new(Shared::new()),
            _stream: None,
        };
        let mut feed = output.feed();
        let block = |value: f32| {
            let samples = vec![[value; 2]; SOUND_BLOCK];
            let master = crate::peaks(&samples);
            let levels = BlockLevels {
                tracks: Vec::new(),
                master,
            };
            Arc::new(SoundBlock { samples, levels })
        };
        feed.publish(1, vec![block(0.25), block(0.5)]);
        output.set_playing(true);
        let heard = |frame: usize| {
            let frame = i64::try_from(frame).unwrap();
            output.shared.seek_to.store(frame, Ordering::Release);
            let mut data = [9.0; 4];
            output.shared.fill(&mut data, 2, 0);
            [data[0], data[2]]
        };
        assert_eq!(heard(SOUND_BLOCK - 1), [0.0, 0.25]);
        assert_eq!(heard(2 * SOUND_BLOCK - 1), [0.25, 0.5]);
        assert_eq!(heard(3 * SOUND_BLOCK - 1), [0.5, 0.0]);
        feed.publish(2, vec![block(-0.5)]);
        assert_eq!(heard(2 * SOUND_BLOCK - 1), [0.0, -0.5]);
    }

    #[test]
    fn the_levels_are_the_ones_of_the_moment_heard() {
        let output = AudioOutput {
            shared: Arc::new(Shared::new()),
            _stream: None,
        };
        let mut samples = vec![[0.0; 2]; SOUND_BLOCK];
        samples[LEVEL_WINDOW * 4 + 7] = [0.5, -1.5];
        let track = TrackId::generate();
        let levels = BlockLevels {
            tracks: vec![(track, crate::peaks(&samples))],
            master: crate::peaks(&samples),
        };
        output
            .feed()
            .publish(0, vec![Arc::new(SoundBlock { samples, levels })]);
        output.seek_ns(210_000_000);
        assert_eq!(output.levels(), None);
        output.set_playing(true);
        assert_eq!(
            output.levels(),
            Some((vec![(track, [0.5, 1.5])], [0.5, 1.5]))
        );
        output.seek_ns(0);
        assert_eq!(output.levels(), Some((vec![(track, [0.0; 2])], [0.0; 2])));
    }

    #[test]
    fn a_seek_moves_the_feed_before_the_callback_runs() {
        let output = AudioOutput {
            shared: Arc::new(Shared::new()),
            _stream: None,
        };
        output.seek_ns(3 * NANOS);
        assert_eq!(output.feed().block(), 12);
    }
}
