use crate::encoders::{open_video, tags};
use crate::failed;
use crate::mastering;
use crate::pixels::planar;
use crate::tag::play_on_apple;
use domain::{Container, DynamicRange, Encoding, FrameRate, MediaError, VideoCodec};
use ffmpeg::format::Pixel;
use ffmpeg::format::sample::{Sample, Type};
use ffmpeg::util::color;
use ffmpeg::{ChannelLayout, Dictionary, Rational, codec};
use ffmpeg_next as ffmpeg;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

const AUDIO_BIT_RATE: usize = 192_000;
const MIXED_RATE: i32 = 48_000;
const UNCOMPRESSED_BLOCK: usize = 1024;

#[derive(Clone, Copy, Debug)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub encoding: Encoding,
}

const fn muxer(container: Container) -> &'static str {
    match container {
        Container::Mov => "mov",
        Container::Wav => "wav",
        Container::M4a => "ipod",
        Container::Mp4 | Container::Images | Container::Image => "mp4",
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Nv12<'a> {
    pub luma: &'a [u8],
    pub chroma: &'a [u8],
    pub stride: usize,
}

struct VideoPart {
    encoder: ffmpeg::encoder::video::Encoder,
    name: &'static str,
    frame_time: Rational,
    frames: i64,
}

pub struct Mp4Writer {
    container: Option<ffmpeg::format::context::Output>,
    partial: PathBuf,
    target: PathBuf,
    video: Option<VideoPart>,
    audio: AudioPart,
    format: VideoFormat,
}

impl Mp4Writer {
    pub fn create(target: &Path, format: VideoFormat) -> Result<Self, MediaError> {
        ffmpeg::init().map_err(failed("start the media library"))?;
        let partial = partial_path(target);
        let mut container = ffmpeg::format::output_as(&partial, muxer(format.encoding.container))
            .map_err(failed("create the output file"))?;
        match Self::open(&mut container, format) {
            Ok((video, audio)) => Ok(Self {
                container: Some(container),
                partial,
                target: target.to_owned(),
                video,
                audio,
                format,
            }),
            Err(error) => {
                drop(container);
                remove(&partial);
                Err(error)
            }
        }
    }

    fn open(
        container: &mut ffmpeg::format::context::Output,
        format: VideoFormat,
    ) -> Result<(Option<VideoPart>, AudioPart), MediaError> {
        let add = failed("add a stream to the output");
        let video = if format.encoding.container.has_picture() {
            let (encoder, name, frame_time) = open_video(format)?;
            let mut stream = container.add_stream(encoder.codec()).map_err(&add)?;
            stream.set_parameters(&encoder);
            stream.set_time_base(frame_time);
            stream.set_avg_frame_rate(frame_time.invert());
            Some(VideoPart {
                encoder,
                name,
                frame_time,
                frames: 0,
            })
        } else {
            None
        };
        let audio = AudioPart::open(&format.encoding, container.nb_streams() as usize)?;
        let mut stream = container.add_stream(audio.encoder.codec()).map_err(&add)?;
        stream.set_parameters(&audio.encoder);
        stream.set_time_base((1, audio.rate));
        if format.encoding.range == DynamicRange::Pq {
            let mut room = Dictionary::new();
            room.set("comment", mastering::ROOM);
            container.set_metadata(room);
        }
        let mut options = Dictionary::new();
        if format.encoding.container == Container::Wav {
            options.set("rf64", "auto");
        } else {
            options.set("movflags", "+faststart");
        }
        container
            .write_header_with(options)
            .map_err(failed("write the output file"))?;
        Ok((video, audio))
    }

    pub fn encoder_name(&self) -> &'static str {
        self.video.as_ref().map_or("sound", |video| video.name)
    }

    pub fn write_video(&mut self, picture: &Nv12<'_>) -> Result<(), MediaError> {
        let (width, height) = (self.format.width, self.format.height);
        let mut frame = ffmpeg::frame::Video::new(Pixel::NV12, width, height);
        for (index, source) in [picture.luma, picture.chroma].into_iter().enumerate() {
            let stride = frame.stride(index);
            let width = width as usize;
            for (to, from) in frame
                .data_mut(index)
                .chunks_mut(stride)
                .zip(source.chunks(picture.stride))
            {
                to[..width].copy_from_slice(&from[..width]);
            }
        }
        let wanted = self.video.as_ref().map(|video| video.encoder.format());
        if wanted == Some(Pixel::YUV420P) {
            frame = apart(&frame);
        }
        self.send(frame)
    }

    pub fn write_master(&mut self, pixels: &[[u16; 4]]) -> Result<(), MediaError> {
        let Some(video) = &self.video else {
            return Ok(());
        };
        let size = (self.format.width, self.format.height);
        let frame = planar(pixels, size, video.encoder.format());
        self.send(frame)
    }

    fn send(&mut self, mut frame: ffmpeg::frame::Video) -> Result<(), MediaError> {
        let Some(video) = &mut self.video else {
            return Ok(());
        };
        let (space, primaries, transfer) = tags(self.format.encoding.range);
        frame.set_color_space(space);
        frame.set_color_range(color::Range::MPEG);
        frame.set_color_primaries(primaries);
        frame.set_color_transfer_characteristic(transfer);
        frame.set_pts(Some(video.frames));
        video.frames += 1;
        video
            .encoder
            .send_frame(&frame)
            .map_err(failed("encode the video"))?;
        self.write_video_packets()
    }

    pub fn write_audio(&mut self, samples: &[[f32; 2]]) -> Result<(), MediaError> {
        self.audio.push(samples)?;
        while self.audio.pending.len() >= self.audio.block {
            self.audio.encode(self.audio.block)?;
            self.audio.write_packets(self.container.as_mut())?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), MediaError> {
        self.audio.drain()?;
        while !self.audio.pending.is_empty() {
            let count = self.audio.pending.len().min(self.audio.block);
            self.audio.encode(count)?;
            self.audio.write_packets(self.container.as_mut())?;
        }
        if let Some(video) = &mut self.video {
            video
                .encoder
                .send_eof()
                .map_err(failed("finish the video"))?;
        }
        self.write_video_packets()?;
        self.audio
            .encoder
            .send_eof()
            .map_err(failed("finish the audio"))?;
        self.audio.write_packets(self.container.as_mut())?;
        if let Some(mut container) = self.container.take() {
            container
                .write_trailer()
                .map_err(failed("finish the output file"))?;
        }
        let tagged = if self.is_h265() && self.video.is_some() {
            play_on_apple(&self.partial)
        } else {
            Ok(())
        };
        let is_pq = self.format.encoding.range == DynamicRange::Pq;
        tagged
            .and_then(|()| {
                if is_pq {
                    mastering::describe(&self.partial)
                } else {
                    Ok(())
                }
            })
            .and_then(|()| std::fs::rename(&self.partial, &self.target))
            .map_err(|error| MediaError::Failed {
                context: "save the output file".into(),
                source: Box::new(error),
            })
    }

    const fn is_h265(&self) -> bool {
        let codec = self.format.encoding.codec;
        matches!(codec, VideoCodec::H265 | VideoCodec::H265TenBits)
    }

    fn write_video_packets(&mut self) -> Result<(), MediaError> {
        let is_hdr10 = self.is_h265() && self.format.encoding.range == DynamicRange::Pq;
        let Some(video) = &mut self.video else {
            return Ok(());
        };
        let mut packet = ffmpeg::Packet::empty();
        while video.encoder.receive_packet(&mut packet).is_ok() {
            if packet.duration() == 0 {
                packet.set_duration(1);
            }
            if is_hdr10 && packet.is_key() {
                packet = mastering::announced(&packet);
            }
            write_packet(self.container.as_mut(), &mut packet, 0, video.frame_time)?;
        }
        Ok(())
    }
}

fn apart(joined: &ffmpeg::frame::Video) -> ffmpeg::frame::Video {
    let (width, height) = (joined.width(), joined.height());
    let mut frame = ffmpeg::frame::Video::new(Pixel::YUV420P, width, height);
    let strides = [0, 1, 2].map(|plane| frame.stride(plane));
    let columns = width as usize;
    let from = joined.data(0).chunks(joined.stride(0));
    for (to, from) in frame.data_mut(0).chunks_mut(strides[0]).zip(from) {
        to[..columns].copy_from_slice(&from[..columns]);
    }
    for (plane, stride) in [(1, strides[1]), (2, strides[2])] {
        let from = joined.data(1).chunks(joined.stride(1));
        for (to, from) in frame.data_mut(plane).chunks_mut(stride).zip(from) {
            let pairs = from[..columns].as_chunks::<2>().0;
            for (to, pair) in to.iter_mut().zip(pairs) {
                *to = pair[plane - 1];
            }
        }
    }
    frame
}

struct AudioPart {
    encoder: ffmpeg::encoder::audio::Encoder,
    resampler: Option<ffmpeg::software::resampling::Context>,
    pending: VecDeque<[f32; 2]>,
    stream: usize,
    rate: i32,
    block: usize,
    samples: i64,
}

impl AudioPart {
    fn open(encoding: &Encoding, stream: usize) -> Result<Self, MediaError> {
        let rate = i32::try_from(encoding.sample_rate).unwrap_or(MIXED_RATE);
        let is_plain = matches!(encoding.container, Container::Mov | Container::Wav);
        let encoder = open_audio(rate, is_plain)?;
        let resampler = (rate != MIXED_RATE)
            .then(|| {
                let planar = Sample::F32(Type::Planar);
                let stereo = ChannelLayout::STEREO;
                ffmpeg::software::resampling::Context::get(
                    planar,
                    stereo,
                    MIXED_RATE.unsigned_abs(),
                    planar,
                    stereo,
                    rate.unsigned_abs(),
                )
            })
            .transpose()
            .map_err(failed("prepare the audio converter"))?;
        let block = match encoder.frame_size() as usize {
            0 => UNCOMPRESSED_BLOCK,
            size => size,
        };
        Ok(Self {
            encoder,
            resampler,
            pending: VecDeque::new(),
            stream,
            rate,
            block,
            samples: 0,
        })
    }

    fn capacity(&self, count: usize) -> usize {
        let rate = usize::try_from(self.rate).unwrap_or(0);
        count * rate / MIXED_RATE.unsigned_abs() as usize + UNCOMPRESSED_BLOCK
    }

    fn converted(&self, count: usize) -> ffmpeg::frame::Audio {
        let size = self.capacity(count);
        let mut frame =
            ffmpeg::frame::Audio::new(Sample::F32(Type::Planar), size, ChannelLayout::STEREO);
        frame.set_rate(self.rate.unsigned_abs());
        frame
    }

    fn take(&mut self, converted: &ffmpeg::frame::Audio) {
        let (left, right) = (converted.plane::<f32>(0), converted.plane::<f32>(1));
        let both = left.iter().zip(right).map(|(left, right)| [*left, *right]);
        self.pending.extend(both.take(converted.samples()));
    }

    fn push(&mut self, samples: &[[f32; 2]]) -> Result<(), MediaError> {
        if self.resampler.is_none() {
            self.pending.extend(samples);
            return Ok(());
        }
        for block in samples.chunks(UNCOMPRESSED_BLOCK) {
            let input = planar_sound(block, MIXED_RATE);
            let mut output = self.converted(block.len());
            if let Some(resampler) = &mut self.resampler {
                resampler
                    .run(&input, &mut output)
                    .map_err(failed("convert the audio"))?;
            }
            self.take(&output);
        }
        Ok(())
    }

    fn drain(&mut self) -> Result<(), MediaError> {
        let mut output = self.converted(UNCOMPRESSED_BLOCK);
        if let Some(resampler) = &mut self.resampler {
            resampler
                .flush(&mut output)
                .map_err(failed("convert the audio"))?;
            self.take(&output);
        }
        Ok(())
    }

    fn encode(&mut self, count: usize) -> Result<(), MediaError> {
        let samples: Vec<[f32; 2]> = self.pending.drain(..count).collect();
        let mut frame = if self.encoder.format() == Sample::I32(Type::Packed) {
            whole_sound(&samples, self.rate)
        } else {
            planar_sound(&samples, self.rate)
        };
        frame.set_pts(Some(self.samples));
        self.samples += i64::try_from(count).unwrap_or(0);
        self.encoder
            .send_frame(&frame)
            .map_err(failed("encode the audio"))
    }

    fn write_packets(
        &mut self,
        mut container: Option<&mut ffmpeg::format::context::Output>,
    ) -> Result<(), MediaError> {
        let mut packet = ffmpeg::Packet::empty();
        while self.encoder.receive_packet(&mut packet).is_ok() {
            write_packet(
                container.as_deref_mut(),
                &mut packet,
                self.stream,
                Rational(1, self.rate),
            )?;
        }
        Ok(())
    }
}

fn planar_sound(samples: &[[f32; 2]], rate: i32) -> ffmpeg::frame::Audio {
    let format = Sample::F32(Type::Planar);
    let mut frame = ffmpeg::frame::Audio::new(format, samples.len(), ChannelLayout::STEREO);
    frame.set_rate(rate.unsigned_abs());
    for channel in 0..2 {
        for (to, from) in frame.plane_mut::<f32>(channel).iter_mut().zip(samples) {
            *to = from[channel];
        }
    }
    frame
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a sound level is limited before it becomes a whole number"
)]
fn whole_sound(samples: &[[f32; 2]], rate: i32) -> ffmpeg::frame::Audio {
    let format = Sample::I32(Type::Packed);
    let mut frame = ffmpeg::frame::Audio::new(format, samples.len(), ChannelLayout::STEREO);
    frame.set_rate(rate.unsigned_abs());
    let levels = samples.iter().flatten();
    for (to, from) in frame
        .data_mut(0)
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(levels)
    {
        let level = f64::from(from.clamp(-1.0, 1.0)) * f64::from(i32::MAX);
        *to = (level as i32).to_ne_bytes();
    }
    frame
}

impl Drop for Mp4Writer {
    fn drop(&mut self) {
        if self.container.take().is_some() || self.partial.exists() {
            remove(&self.partial);
        }
    }
}

fn write_packet(
    container: Option<&mut ffmpeg::format::context::Output>,
    packet: &mut ffmpeg::Packet,
    stream: usize,
    base: Rational,
) -> Result<(), MediaError> {
    let Some(container) = container else {
        return Ok(());
    };
    let target = container
        .stream(stream)
        .map_or(base, |stream| stream.time_base());
    packet.set_stream(stream);
    packet.rescale_ts(base, target);
    packet
        .write_interleaved(container)
        .map_err(failed("write the output file"))
}

fn remove(path: &Path) {
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "a partial file could not be removed");
    }
}

fn partial_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(".partial");
    target.with_file_name(name)
}

fn open_audio(rate: i32, is_plain: bool) -> Result<ffmpeg::encoder::audio::Encoder, MediaError> {
    let open = failed("open the audio encoder");
    let (id, format) = if is_plain {
        (codec::Id::PCM_S24LE, Sample::I32(Type::Packed))
    } else {
        (codec::Id::AAC, Sample::F32(Type::Planar))
    };
    let found = ffmpeg::encoder::find(id)
        .ok_or(ffmpeg::Error::EncoderNotFound)
        .map_err(&open)?;
    codec::context::Context::new_with_codec(found)
        .encoder()
        .audio()
        .and_then(|mut encoder| {
            encoder.set_rate(rate);
            encoder.set_channel_layout(ChannelLayout::STEREO);
            encoder.set_format(format);
            if !is_plain {
                encoder.set_bit_rate(AUDIO_BIT_RATE);
            }
            encoder.set_time_base((1, rate));
            encoder.set_flags(codec::Flags::GLOBAL_HEADER);
            encoder.open_as(found)
        })
        .map_err(open)
}
