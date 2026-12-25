use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use thiserror::Error;

pub const SPEECH_RATE: u32 = 16_000;
const LONGEST_SECONDS: usize = 120;

#[derive(Debug, Error)]
pub enum RecordError {
    #[error("there is no microphone")]
    NoDevice,
    #[error("the microphone could not be opened")]
    Device(#[from] cpal::Error),
    #[error("the microphone has an unsupported format")]
    Format,
    #[error("the recording stopped unexpectedly")]
    Stopped,
}

struct Take {
    samples: Vec<f32>,
    rate: u32,
    channels: usize,
}

pub struct Recorder {
    stop: Sender<()>,
    worker: JoinHandle<Take>,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a block holds a handful of samples"
)]
fn speech(take: &Take) -> Vec<f32> {
    let frames = take.samples.len() / take.channels.max(1);
    let (from, to) = (take.rate as usize, SPEECH_RATE as usize);
    let length = frames * to / from.max(1);
    (0..length)
        .map(|index| {
            let start = index * from / to;
            let end = ((index + 1) * from / to).clamp(start + 1, frames);
            let block = &take.samples[start * take.channels..end * take.channels];
            block.iter().sum::<f32>() / block.len().max(1) as f32
        })
        .collect()
}

fn listen(ready: &Sender<Result<(), RecordError>>, stop: &std::sync::mpsc::Receiver<()>) -> Take {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let opened = open(&heard);
    let (stream, rate, channels) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            if ready.send(Err(error)).is_err() {
                tracing::debug!("nobody waited for the microphone");
            }
            return Take {
                samples: Vec::new(),
                rate: SPEECH_RATE,
                channels: 1,
            };
        }
    };
    if ready.send(Ok(())).is_ok() && stop.recv().is_err() {
        tracing::debug!("the recording was dropped");
    }
    drop(stream);
    let samples = std::mem::take(&mut *heard.lock().unwrap_or_else(PoisonError::into_inner));
    Take {
        samples,
        rate,
        channels,
    }
}

type Opened = (cpal::Stream, u32, usize);

fn open(heard: &Arc<Mutex<Vec<f32>>>) -> Result<Opened, RecordError> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or(RecordError::NoDevice)?;
    let supported = device.default_input_config()?;
    if supported.sample_format() != SampleFormat::F32 {
        return Err(RecordError::Format);
    }
    let config: cpal::StreamConfig = supported.into();
    let (rate, channels) = (config.sample_rate, usize::from(config.channels));
    let limit = rate as usize * channels * LONGEST_SECONDS;
    let heard = Arc::clone(heard);
    let stream = device.build_input_stream(
        config,
        move |data: &[f32], _: &cpal::InputCallbackInfo| {
            let mut heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
            let room = limit.saturating_sub(heard.len()).min(data.len());
            heard.extend_from_slice(&data[..room]);
        },
        |error| tracing::warn!(%error, "the microphone failed"),
        None,
    )?;
    stream.play()?;
    Ok((stream, rate, channels))
}

impl Recorder {
    pub fn start() -> Result<Self, RecordError> {
        let (stop, stopped) = channel();
        let (ready, opened) = channel();
        let worker = std::thread::spawn(move || listen(&ready, &stopped));
        opened.recv().map_err(|_| RecordError::Stopped)??;
        Ok(Self { stop, worker })
    }

    pub fn finish(self) -> Result<Vec<f32>, RecordError> {
        drop(self.stop);
        let take = self.worker.join().map_err(|_| RecordError::Stopped)?;
        Ok(speech(&take))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_microphone_becomes_mono_speech() {
        let stereo = Take {
            samples: [0.2, 0.4].repeat(48_000),
            rate: 48_000,
            channels: 2,
        };
        let samples = speech(&stereo);
        assert_eq!(samples.len(), 16_000);
        assert!(samples.iter().all(|sample| (sample - 0.3).abs() < 1e-3));
        let slow = Take {
            samples: vec![0.5; 8000],
            rate: 8000,
            channels: 1,
        };
        assert_eq!(speech(&slow).len(), 16_000);
        let empty = Take {
            samples: Vec::new(),
            rate: 44_100,
            channels: 1,
        };
        assert_eq!(speech(&empty), [] as [f32; 0]);
    }
}
