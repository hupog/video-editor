use crate::failed;
use domain::{Container, Encoding, FrameRate, MediaError, VideoCodec};
use ffmpeg::format::Pixel;
use ffmpeg::format::sample::{Sample, Type};
use ffmpeg::util::color;
use ffmpeg::{ChannelLayout, Dictionary, Rational, codec};
use ffmpeg_next as ffmpeg;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

const H264_ENCODERS: [&str; 5] = [
    "h264_nvenc",
    "h264_qsv",
    "h264_amf",
    "h264_mf",
    "h264_videotoolbox",
];
const AUDIO_BIT_RATE: usize = 192_000;
const AUDIO_RATE: i32 = 48_000;
const VIDEO_STREAM: usize = 0;
const AUDIO_STREAM: usize = 1;

#[derive(Clone, Copy, Debug)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub encoding: Encoding,
}

const fn muxer(container: Container) -> &'static str {
    match container {
        Container::Mp4 => "mp4",
    }
}

const fn encoders(codec: VideoCodec) -> &'static [&'static str] {
    match codec {
        VideoCodec::H264 => &H264_ENCODERS,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Nv12<'a> {
    pub luma: &'a [u8],
    pub chroma: &'a [u8],
    pub stride: usize,
}

pub struct Mp4Writer {
    container: Option<ffmpeg::format::context::Output>,
    partial: PathBuf,
    target: PathBuf,
    video: ffmpeg::encoder::video::Encoder,
    audio: ffmpeg::encoder::audio::Encoder,
    encoder_name: &'static str,
    format: VideoFormat,
    frame_time: Rational,
    pending: VecDeque<[f32; 2]>,
    frames: i64,
    samples: i64,
}

impl Mp4Writer {
    pub fn create(target: &Path, format: VideoFormat) -> Result<Self, MediaError> {
        ffmpeg::init().map_err(failed("start the media library"))?;
        let partial = partial_path(target);
        let mut container = ffmpeg::format::output_as(&partial, muxer(format.encoding.container))
            .map_err(failed("create the output file"))?;
        let opened = Self::open(&mut container, format);
        match opened {
            Ok((video, audio, encoder_name, frame_time)) => Ok(Self {
                container: Some(container),
                partial,
                target: target.to_owned(),
                video,
                audio,
                encoder_name,
                format,
                frame_time,
                pending: VecDeque::new(),
                frames: 0,
                samples: 0,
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
    ) -> Result<
        (
            ffmpeg::encoder::video::Encoder,
            ffmpeg::encoder::audio::Encoder,
            &'static str,
            Rational,
        ),
        MediaError,
    > {
        let (video, encoder_name, frame_time) = open_video(format)?;
        let audio = open_audio()?;
        let add = failed("add a stream to the output");
        let mut stream = container.add_stream(video.codec()).map_err(&add)?;
        stream.set_parameters(&video);
        stream.set_time_base(frame_time);
        stream.set_avg_frame_rate(frame_time.invert());
        let mut stream = container.add_stream(audio.codec()).map_err(&add)?;
        stream.set_parameters(&audio);
        stream.set_time_base((1, AUDIO_RATE));
        let mut options = Dictionary::new();
        options.set("movflags", "+faststart");
        container
            .write_header_with(options)
            .map_err(failed("write the output file"))?;
        Ok((video, audio, encoder_name, frame_time))
    }

    pub const fn encoder_name(&self) -> &'static str {
        self.encoder_name
    }

    pub fn write_video(&mut self, picture: &Nv12<'_>) -> Result<(), MediaError> {
        let mut frame =
            ffmpeg::frame::Video::new(Pixel::NV12, self.format.width, self.format.height);
        for (index, source) in [picture.luma, picture.chroma].into_iter().enumerate() {
            let stride = frame.stride(index);
            let width = self.format.width as usize;
            for (to, from) in frame
                .data_mut(index)
                .chunks_mut(stride)
                .zip(source.chunks(picture.stride))
            {
                to[..width].copy_from_slice(&from[..width]);
            }
        }
        frame.set_color_space(color::Space::BT709);
        frame.set_color_range(color::Range::MPEG);
        frame.set_color_primaries(color::Primaries::BT709);
        frame.set_color_transfer_characteristic(color::TransferCharacteristic::BT709);
        frame.set_pts(Some(self.frames));
        self.frames += 1;
        self.video
            .send_frame(&frame)
            .map_err(failed("encode the video"))?;
        self.write_video_packets()
    }

    pub fn write_audio(&mut self, samples: &[[f32; 2]]) -> Result<(), MediaError> {
        self.pending.extend(samples);
        let size = self.audio.frame_size() as usize;
        while self.pending.len() >= size {
            self.encode_audio(size)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), MediaError> {
        if !self.pending.is_empty() {
            self.encode_audio(self.pending.len())?;
        }
        self.video.send_eof().map_err(failed("finish the video"))?;
        self.write_video_packets()?;
        self.audio.send_eof().map_err(failed("finish the audio"))?;
        self.write_audio_packets()?;
        if let Some(mut container) = self.container.take() {
            container
                .write_trailer()
                .map_err(failed("finish the output file"))?;
        }
        std::fs::rename(&self.partial, &self.target).map_err(|error| MediaError::Failed {
            context: "save the output file".into(),
            source: Box::new(error),
        })
    }

    fn encode_audio(&mut self, count: usize) -> Result<(), MediaError> {
        let mut frame =
            ffmpeg::frame::Audio::new(Sample::F32(Type::Planar), count, ChannelLayout::STEREO);
        frame.set_rate(AUDIO_RATE.unsigned_abs());
        frame.set_pts(Some(self.samples));
        let samples: Vec<[f32; 2]> = self.pending.drain(..count).collect();
        for channel in 0..2 {
            for (to, from) in frame.plane_mut::<f32>(channel).iter_mut().zip(&samples) {
                *to = from[channel];
            }
        }
        self.samples += i64::try_from(count).unwrap_or(0);
        self.audio
            .send_frame(&frame)
            .map_err(failed("encode the audio"))?;
        self.write_audio_packets()
    }

    fn write_video_packets(&mut self) -> Result<(), MediaError> {
        let mut packet = ffmpeg::Packet::empty();
        while self.video.receive_packet(&mut packet).is_ok() {
            if packet.duration() == 0 {
                packet.set_duration(1);
            }
            write_packet(
                self.container.as_mut(),
                &mut packet,
                VIDEO_STREAM,
                self.frame_time,
            )?;
        }
        Ok(())
    }

    fn write_audio_packets(&mut self) -> Result<(), MediaError> {
        let mut packet = ffmpeg::Packet::empty();
        while self.audio.receive_packet(&mut packet).is_ok() {
            write_packet(
                self.container.as_mut(),
                &mut packet,
                AUDIO_STREAM,
                Rational(1, AUDIO_RATE),
            )?;
        }
        Ok(())
    }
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

fn open_video(
    format: VideoFormat,
) -> Result<(ffmpeg::encoder::video::Encoder, &'static str, Rational), MediaError> {
    let part = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    let rate = Rational(part(format.frame_rate.num()), part(format.frame_rate.den()));
    let mut last = ffmpeg::Error::EncoderNotFound;
    let bit_rate = format.encoding.video_bit_rate;
    for name in encoders(format.encoding.codec) {
        let Some(found) = ffmpeg::encoder::find_by_name(name) else {
            continue;
        };
        let opened = codec::context::Context::new_with_codec(found)
            .encoder()
            .video()
            .and_then(|mut encoder| {
                encoder.set_width(format.width);
                encoder.set_height(format.height);
                encoder.set_format(Pixel::NV12);
                encoder.set_time_base(rate.invert());
                encoder.set_frame_rate(Some(rate));
                encoder.set_bit_rate(bit_rate);
                encoder.set_max_bit_rate(bit_rate * 3 / 2);
                encoder.set_gop(60);
                encoder.set_max_b_frames(0);
                encoder.set_colorspace(color::Space::BT709);
                encoder.set_color_range(color::Range::MPEG);
                encoder.set_color_primaries(color::Primaries::BT709);
                encoder.set_color_transfer_characteristic(color::TransferCharacteristic::BT709);
                encoder.set_flags(codec::Flags::GLOBAL_HEADER);
                encoder.open_as(found)
            });
        match opened {
            Ok(encoder) => {
                tracing::info!(name, "video encoder opened");
                return Ok((encoder, name, rate.invert()));
            }
            Err(error) => {
                tracing::debug!(name, %error, "video encoder not available");
                last = error;
            }
        }
    }
    Err(failed("open a video encoder")(last))
}

fn open_audio() -> Result<ffmpeg::encoder::audio::Encoder, MediaError> {
    let open = failed("open the audio encoder");
    let found = ffmpeg::encoder::find(codec::Id::AAC)
        .ok_or(ffmpeg::Error::EncoderNotFound)
        .map_err(&open)?;
    codec::context::Context::new_with_codec(found)
        .encoder()
        .audio()
        .and_then(|mut encoder| {
            encoder.set_rate(AUDIO_RATE);
            encoder.set_channel_layout(ChannelLayout::STEREO);
            encoder.set_format(Sample::F32(Type::Planar));
            encoder.set_bit_rate(AUDIO_BIT_RATE);
            encoder.set_time_base((1, AUDIO_RATE));
            encoder.set_flags(codec::Flags::GLOBAL_HEADER);
            encoder.open_as(found)
        })
        .map_err(open)
}
