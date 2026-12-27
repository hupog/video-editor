use crate::{failed, next_packet, open, origin, seek, to_time};
use domain::{CancelFlag, MediaError, TICKS_PER_SECOND, TimeCode, TimeRange};
use ffmpeg::ChannelLayout;
use ffmpeg::format::sample::{Sample, Type};
use ffmpeg_next as ffmpeg;
use std::path::Path;

const FILTER_ROOM: usize = 1024;
const PREROLL: TimeCode = TimeCode::from_millis(200);
const LONGEST_FRAME: TimeCode = TimeCode::from_millis(60_000);
const LONGEST_GAP: TimeCode = TimeCode::from_millis(3600 * 1000);
const LONGEST: TimeCode = TimeCode::from_millis(24 * 3600 * 1000);
const LOUDEST: f32 = 1000.0;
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

pub struct SoundReader {
    input: ffmpeg::format::context::Input,
    decoder: ffmpeg::decoder::Audio,
    stream: usize,
    base: ffmpeg::Rational,
    zero: TimeCode,
    format: AudioFormat,
    resampler: Option<ffmpeg::software::resampling::Context>,
    cursor: Option<i64>,
    frame: ffmpeg::frame::Audio,
    finished: bool,
}

impl SoundReader {
    pub fn open(
        path: &Path,
        zero: TimeCode,
        from: TimeCode,
        format: AudioFormat,
    ) -> Result<Self, MediaError> {
        let mut input = open(path)?;
        let stream = input
            .streams()
            .best(ffmpeg::media::Type::Audio)
            .ok_or_else(|| MediaError::Unsupported(path.display().to_string()))?;
        let (index, base) = (stream.index(), stream.time_base());
        let decoder = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
            .and_then(|context| context.decoder().audio())
            .map_err(failed("start the audio decoder"))?;
        let origin = origin(&input);
        if from > PREROLL {
            seek(&mut input, from - PREROLL + origin)?;
        }
        Ok(Self {
            input,
            decoder,
            stream: index,
            base,
            zero: origin + zero,
            format,
            resampler: None,
            cursor: None,
            frame: ffmpeg::frame::Audio::empty(),
            finished: false,
        })
    }

    pub fn next_samples(
        &mut self,
        cancel: &CancelFlag,
    ) -> Result<Option<(i64, Vec<f32>)>, MediaError> {
        loop {
            if cancel.is_cancelled() {
                return Err(MediaError::Cancelled);
            }
            if self.decoder.receive_frame(&mut self.frame).is_ok() {
                return self.converted().map(Some);
            }
            if self.finished {
                return Ok(None);
            }
            self.feed()?;
        }
    }

    fn next_near(&mut self, cancel: &CancelFlag) -> Result<Option<(i64, Vec<f32>)>, MediaError> {
        let end = self.cursor.unwrap_or(0);
        let found = self.next_samples(cancel)?;
        let gap = found.as_ref().map(|(at, _)| at.saturating_sub(end));
        if gap.is_some_and(|gap| gap > self.format.frames(LONGEST_GAP)) {
            return Err(MediaError::Unsupported(
                "the sound has a gap of more than an hour".into(),
            ));
        }
        Ok(found)
    }

    fn feed(&mut self) -> Result<(), MediaError> {
        match next_packet(&mut self.input) {
            Ok(packet) if packet.stream() != self.stream => Ok(()),
            Ok(packet) => match self.decoder.send_packet(&packet) {
                Ok(()) | Err(ffmpeg::Error::InvalidData) => Ok(()),
                Err(error) => Err(failed("decode the audio")(error)),
            },
            Err(ffmpeg::Error::Eof) => {
                self.finished = true;
                self.decoder
                    .send_eof()
                    .map_err(failed("finish decoding the audio"))
            }
            Err(error) => Err(failed("read the file")(error)),
        }
    }

    fn converted(&mut self) -> Result<(i64, Vec<f32>), MediaError> {
        let decoded = &mut self.frame;
        let time = decoded
            .timestamp()
            .or(decoded.pts())
            .map(|value| to_time(value, self.base) - self.zero);
        if decoded.channel_layout().is_empty() {
            decoded.set_channel_layout(ChannelLayout::default(i32::from(decoded.channels())));
        }
        self.resampler = self.resampler.take().filter(|resampler| {
            let input = resampler.input();
            input.format == decoded.format()
                && input.channel_layout == decoded.channel_layout()
                && input.rate == decoded.rate()
        });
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
        let mut converted = room_for(decoded, self.format)?;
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
        let values = converted
            .data(0)
            .as_chunks::<4>()
            .0
            .iter()
            .take(count * self.format.channels)
            .map(|bytes| possible(f32::from_ne_bytes(*bytes)))
            .collect();
        self.cursor = Some(at + i64::try_from(count).unwrap_or(0));
        Ok((at, values))
    }
}

pub fn read_audio(
    path: &Path,
    range: Option<TimeRange>,
    format: AudioFormat,
    cancel: &CancelFlag,
) -> Result<Vec<f32>, MediaError> {
    let start = range.map_or(TimeCode::ZERO, |range| range.start());
    let mut reader = SoundReader::open(path, start, start, format)?;
    let mut output = Output {
        samples: Vec::new(),
        limit: range.map(|range| format.frames(range.duration())),
        format,
    };
    let next = |reader: &mut SoundReader| match range {
        Some(_) => reader.next_samples(cancel),
        None => reader.next_near(cancel),
    };
    while let Some((at, values)) = next(&mut reader)? {
        output.write(at, &values)?;
        if matches!((reader.cursor, output.limit), (Some(end), Some(limit)) if end >= limit) {
            break;
        }
    }
    if let Some(limit) = output.limit {
        let length = usize::try_from(limit).unwrap_or(0) * format.channels;
        lengthen(&mut output.samples, length)?;
    }
    Ok(output.samples)
}

pub fn visit_audio(
    path: &Path,
    format: AudioFormat,
    cancel: &CancelFlag,
    mut visit: impl FnMut(usize, &[f32]),
) -> Result<(), MediaError> {
    let mut reader = SoundReader::open(path, TimeCode::ZERO, TimeCode::ZERO, format)?;
    let longest = format.frames(LONGEST);
    while let Some((at, values)) = reader.next_near(cancel)? {
        for (frame, position) in values.chunks_exact(format.channels).zip(at..) {
            if position >= longest {
                return Err(too_long());
            }
            if let Ok(position) = usize::try_from(position) {
                visit(position, frame);
            }
        }
    }
    Ok(())
}

const fn possible(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-LOUDEST, LOUDEST)
    } else {
        0.0
    }
}

fn too_long() -> MediaError {
    MediaError::Unsupported("the sound is too long".into())
}

fn room_for(
    decoded: &ffmpeg::frame::Audio,
    format: AudioFormat,
) -> Result<ffmpeg::frame::Audio, MediaError> {
    let rate = u64::from(decoded.rate().max(1));
    let length = decoded.samples() as u64 * u64::from(format.sample_rate) / rate;
    let samples = i64::try_from(length)
        .ok()
        .filter(|length| *length <= format.frames(LONGEST_FRAME))
        .and_then(|length| usize::try_from(length).ok())
        .ok_or_else(too_long)?;
    Ok(ffmpeg::frame::Audio::new(
        Sample::F32(Type::Packed),
        samples + FILTER_ROOM,
        format.layout(),
    ))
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
    limit: Option<i64>,
    format: AudioFormat,
}

impl Output {
    fn write(&mut self, at: i64, values: &[f32]) -> Result<(), MediaError> {
        let longest = self.format.frames(LONGEST);
        for (frame, position) in values.chunks_exact(self.format.channels).zip(at..) {
            if self.limit.is_some_and(|limit| position >= limit) {
                return Ok(());
            }
            if self.limit.is_none() && position >= longest {
                return Err(too_long());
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
