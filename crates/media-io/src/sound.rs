use crate::{failed, open, origin, seek, to_time};
use domain::{CancelFlag, MediaError, TICKS_PER_SECOND, TimeCode, TimeRange};
use ffmpeg::ChannelLayout;
use ffmpeg::format::sample::{Sample, Type};
use ffmpeg_next as ffmpeg;
use std::path::Path;

const FILTER_ROOM: usize = 1024;
const PREROLL: TimeCode = TimeCode::from_millis(200);
const LONGEST: TimeCode = TimeCode::from_millis(24 * 3600 * 1000);
const MAX_DRIFT_MS: i64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: usize,
}

impl AudioFormat {
    fn frames(self, time: TimeCode) -> i64 {
        let frames =
            i128::from(time.ticks()) * i128::from(self.sample_rate) / i128::from(TICKS_PER_SECOND);
        i64::try_from(frames).unwrap_or(i64::MAX)
    }

    fn layout(self) -> ChannelLayout {
        ChannelLayout::default(i32::try_from(self.channels).unwrap_or(2))
    }
}

pub fn read_audio(
    path: &Path,
    range: Option<TimeRange>,
    format: AudioFormat,
    cancel: &CancelFlag,
) -> Result<Vec<f32>, MediaError> {
    let mut input = open(path)?;
    let stream = input
        .streams()
        .best(ffmpeg::media::Type::Audio)
        .ok_or_else(|| MediaError::Unsupported(path.display().to_string()))?;
    let (index, base) = (stream.index(), stream.time_base());
    let mut decoder = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
        .and_then(|context| context.decoder().audio())
        .map_err(failed("start the audio decoder"))?;
    let zero = origin(&input);
    let start = range.map_or(TimeCode::ZERO, |range| range.start());
    if start > PREROLL {
        seek(&mut input, start - PREROLL + zero)?;
    }
    let mut output = Output {
        samples: Vec::new(),
        cursor: None,
        limit: range.map(|range| format.frames(range.duration())),
        format,
        resampler: None,
    };
    let mut packet = ffmpeg::Packet::empty();
    let mut frame = ffmpeg::frame::Audio::empty();
    let mut finished = false;
    while !finished {
        if cancel.is_cancelled() {
            return Err(MediaError::Cancelled);
        }
        match packet.read(&mut input) {
            Ok(()) if packet.stream() != index => continue,
            Ok(()) => match decoder.send_packet(&packet) {
                Ok(()) => {}
                Err(ffmpeg::Error::InvalidData) => continue,
                Err(error) => return Err(failed("decode the audio")(error)),
            },
            Err(ffmpeg::Error::Eof) => {
                decoder
                    .send_eof()
                    .map_err(failed("finish decoding the audio"))?;
                finished = true;
            }
            Err(error) => return Err(failed("read the file")(error)),
        }
        while decoder.receive_frame(&mut frame).is_ok() {
            let time = frame
                .timestamp()
                .or(frame.pts())
                .map(|value| to_time(value, base) - zero - start);
            output.push(&mut frame, time)?;
            if output.is_full() {
                finished = true;
                break;
            }
        }
    }
    if let Some(limit) = output.limit {
        let length = usize::try_from(limit).unwrap_or(0) * format.channels;
        lengthen(&mut output.samples, length)?;
    }
    Ok(output.samples)
}

fn room_for(decoded: &ffmpeg::frame::Audio, format: AudioFormat) -> ffmpeg::frame::Audio {
    let rate = u64::from(decoded.rate().max(1));
    let longest = decoded.samples() as u64 * u64::from(format.sample_rate) / rate;
    let samples = usize::try_from(longest).unwrap_or(0) + FILTER_ROOM;
    ffmpeg::frame::Audio::new(Sample::F32(Type::Packed), samples, format.layout())
}

fn lengthen(samples: &mut Vec<f32>, length: usize) -> Result<(), MediaError> {
    let missing = length.saturating_sub(samples.len());
    samples
        .try_reserve(missing)
        .map_err(|error| MediaError::Failed {
            context: "hold the sound in memory".into(),
            source: Box::new(error),
        })?;
    samples.resize(length, 0.0);
    Ok(())
}

struct Output {
    samples: Vec<f32>,
    cursor: Option<i64>,
    limit: Option<i64>,
    format: AudioFormat,
    resampler: Option<ffmpeg::software::resampling::Context>,
}

impl Output {
    fn is_full(&self) -> bool {
        matches!((self.cursor, self.limit), (Some(cursor), Some(limit)) if cursor >= limit)
    }

    fn push(
        &mut self,
        decoded: &mut ffmpeg::frame::Audio,
        time: Option<TimeCode>,
    ) -> Result<(), MediaError> {
        if decoded.channel_layout().is_empty() {
            decoded.set_channel_layout(ChannelLayout::default(i32::from(decoded.channels())));
        }
        let resampler = match &mut self.resampler {
            Some(resampler) => resampler,
            empty => empty.insert(
                ffmpeg::software::resampling::Context::get(
                    decoded.format(),
                    decoded.channel_layout(),
                    decoded.rate(),
                    Sample::F32(Type::Packed),
                    self.format.layout(),
                    self.format.sample_rate,
                )
                .map_err(failed("prepare the audio converter"))?,
            ),
        };
        let mut converted = room_for(decoded, self.format);
        resampler
            .run(decoded, &mut converted)
            .map_err(failed("convert the audio"))?;
        let expected = time.map(|time| self.format.frames(time));
        let tolerance = i64::from(self.format.sample_rate) * MAX_DRIFT_MS / 1000;
        let at = match (self.cursor, expected) {
            (Some(cursor), Some(expected)) if (expected - cursor).abs() > tolerance => expected,
            (Some(cursor), _) => cursor,
            (None, expected) => expected.unwrap_or(0),
        };
        let count = converted.samples();
        let values: Vec<f32> = converted
            .data(0)
            .as_chunks::<4>()
            .0
            .iter()
            .take(count * self.format.channels)
            .map(|bytes| f32::from_ne_bytes(*bytes))
            .collect();
        self.write(at, &values)?;
        self.cursor = Some(at + i64::try_from(count).unwrap_or(0));
        Ok(())
    }

    fn write(&mut self, at: i64, values: &[f32]) -> Result<(), MediaError> {
        let longest = self.format.frames(LONGEST);
        for (frame, position) in values.chunks_exact(self.format.channels).zip(at..) {
            if self.limit.is_some_and(|limit| position >= limit) {
                return Ok(());
            }
            if self.limit.is_none() && position >= longest {
                return Err(MediaError::Unsupported("the sound is too long".into()));
            }
            let Ok(position) = usize::try_from(position) else {
                continue;
            };
            let start = position * self.format.channels;
            let end = start + self.format.channels;
            if self.samples.len() < end {
                lengthen(&mut self.samples, end)?;
            }
            self.samples[start..end].copy_from_slice(frame);
        }
        Ok(())
    }
}
