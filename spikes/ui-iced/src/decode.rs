use crate::audio;
use crate::clock::AudioShared;
use anyhow::{Context, Result};
use ffmpeg_next as ffmpeg;
use rtrb::Producer;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

pub struct DecodedFrame {
    pub generation: u64,
    pub pts_ns: i64,
    pub picture: ffmpeg::frame::Video,
}

pub struct Seek {
    pub target_ns: i64,
}

pub fn run(
    path: PathBuf,
    shared: Arc<AudioShared>,
    frames: SyncSender<DecodedFrame>,
    seeks: Receiver<Seek>,
) -> Result<()> {
    ffmpeg::init()?;
    let output = audio::open(Arc::clone(&shared))?;
    let _stream = output.stream;
    let mut input = ffmpeg::format::input(&path)?;
    let (video_index, video_base, video) = stream_of(&input, ffmpeg::media::Type::Video)?;
    let (audio_index, audio_base, sound) = stream_of(&input, ffmpeg::media::Type::Audio)?;
    let mut context = ffmpeg::codec::context::Context::from_parameters(video)?;
    context.set_threading(ffmpeg::threading::Config {
        kind: ffmpeg::threading::Type::Frame,
        count: 3,
    });
    let mut video = context.decoder().video()?;
    let mut sound = ffmpeg::codec::context::Context::from_parameters(sound)?
        .decoder()
        .audio()?;
    let resampler = ffmpeg::software::resampling::Context::get(
        sound.format(),
        sound.channel_layout(),
        sound.rate(),
        ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Packed),
        ffmpeg::ChannelLayout::STEREO,
        output.sample_rate,
    )?;
    let mut sink = Sink {
        shared,
        frames,
        seeks,
        samples: output.samples,
        resampler,
        generation: 0,
        target_ns: 0,
        audio_started: false,
        pending_seek: None,
    };
    loop {
        if let Some(seek) = sink.pending_seek.take() {
            let microseconds = seek.target_ns / 1000;
            input.seek(microseconds, ..microseconds + 1)?;
            video.flush();
            sound.flush();
            sink.begin_generation(seek.target_ns);
        }
        let mut packet = ffmpeg::Packet::empty();
        if packet.read(&mut input).is_err() {
            match sink.seeks.recv() {
                Ok(seek) => sink.pending_seek = Some(seek),
                Err(_) => return Ok(()),
            }
            continue;
        }
        let delivered = if packet.stream() == video_index {
            video.send_packet(&packet)?;
            sink.drain_video(&mut video, video_base)
        } else if packet.stream() == audio_index {
            sound.send_packet(&packet)?;
            sink.drain_audio(&mut sound, audio_base)?
        } else {
            true
        };
        if !delivered && sink.pending_seek.is_none() {
            return Ok(());
        }
    }
}

pub fn run_silent(path: PathBuf, frames: SyncSender<DecodedFrame>) -> Result<()> {
    ffmpeg::init()?;
    let mut input = ffmpeg::format::input(&path)?;
    let (index, base, parameters) = stream_of(&input, ffmpeg::media::Type::Video)?;
    let mut context = ffmpeg::codec::context::Context::from_parameters(parameters)?;
    context.set_threading(ffmpeg::threading::Config {
        kind: ffmpeg::threading::Type::Frame,
        count: 3,
    });
    let mut decoder = context.decoder().video()?;
    let mut packet = ffmpeg::Packet::empty();
    while packet.read(&mut input).is_ok() {
        if packet.stream() != index {
            continue;
        }
        decoder.send_packet(&packet)?;
        let mut picture = ffmpeg::frame::Video::empty();
        while decoder.receive_frame(&mut picture).is_ok() {
            let pts_ns = (picture.pts().unwrap_or(0) as f64 * base) as i64;
            let picture = std::mem::replace(&mut picture, ffmpeg::frame::Video::empty());
            let item = DecodedFrame {
                generation: 0,
                pts_ns,
                picture,
            };
            if frames.send(item).is_err() {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn stream_of(
    input: &ffmpeg::format::context::Input,
    kind: ffmpeg::media::Type,
) -> Result<(usize, f64, ffmpeg::codec::Parameters)> {
    let stream = input.streams().best(kind).context("missing stream")?;
    Ok((
        stream.index(),
        f64::from(stream.time_base()) * 1e9,
        stream.parameters(),
    ))
}

struct Sink {
    shared: Arc<AudioShared>,
    frames: SyncSender<DecodedFrame>,
    seeks: Receiver<Seek>,
    samples: Producer<[f32; 2]>,
    resampler: ffmpeg::software::resampling::Context,
    generation: u64,
    target_ns: i64,
    audio_started: bool,
    pending_seek: Option<Seek>,
}

impl Sink {
    fn begin_generation(&mut self, target_ns: i64) {
        self.generation = self.shared.requested_generation.load(Ordering::Acquire);
        self.target_ns = target_ns;
        self.audio_started = false;
        self.shared
            .flushing_generation
            .store(self.generation, Ordering::Release);
        let deadline = Instant::now() + Duration::from_millis(200);
        while self.shared.flushed_generation.load(Ordering::Acquire) != self.generation
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn poll_seek(&mut self) -> bool {
        while let Ok(seek) = self.seeks.try_recv() {
            self.pending_seek = Some(seek);
        }
        self.pending_seek.is_some()
    }

    fn drain_video(&mut self, decoder: &mut ffmpeg::decoder::Video, base: f64) -> bool {
        let mut picture = ffmpeg::frame::Video::empty();
        while decoder.receive_frame(&mut picture).is_ok() {
            let pts_ns = (picture.pts().unwrap_or(0) as f64 * base) as i64;
            if pts_ns < self.target_ns {
                continue;
            }
            let full = std::mem::replace(&mut picture, ffmpeg::frame::Video::empty());
            let mut item = DecodedFrame {
                generation: self.generation,
                pts_ns,
                picture: full,
            };
            loop {
                match self.frames.try_send(item) {
                    Ok(()) => break,
                    Err(TrySendError::Disconnected(_)) => return false,
                    Err(TrySendError::Full(back)) => item = back,
                }
                if self.poll_seek() {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        true
    }

    fn drain_audio(&mut self, decoder: &mut ffmpeg::decoder::Audio, base: f64) -> Result<bool> {
        let mut decoded = ffmpeg::frame::Audio::empty();
        while decoder.receive_frame(&mut decoded).is_ok() {
            let pts_ns = (decoded.pts().unwrap_or(0) as f64 * base) as i64;
            if pts_ns < self.target_ns {
                continue;
            }
            let mut converted = ffmpeg::frame::Audio::empty();
            self.resampler.run(&decoded, &mut converted)?;
            if !self.audio_started {
                self.shared.base_pts_ns.store(pts_ns, Ordering::Release);
                self.audio_started = true;
            }
            for &(left, right) in converted.plane::<(f32, f32)>(0) {
                while self.samples.push([left, right]).is_err() {
                    if self.poll_seek() {
                        return Ok(false);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        Ok(true)
    }
}
