use crate::writer::VideoFormat;
use crate::{Pixels, failed};
use domain::{DnxHr, DynamicRange, Encoding, FrameRate, MediaError, ProRes, VideoCodec};
use ffmpeg::format::Pixel;
use ffmpeg::util::color;
use ffmpeg::{Dictionary, Rational, codec, threading};
use ffmpeg_next as ffmpeg;

const H264: [&str; 5] = [
    "h264_nvenc",
    "h264_qsv",
    "h264_amf",
    "h264_mf",
    "h264_videotoolbox",
];
const H265: [&str; 6] = [
    "hevc_nvenc",
    "hevc_qsv",
    "hevc_amf",
    "hevc_mf",
    "hevc_videotoolbox",
    "libkvazaar",
];
const H265_TEN_BITS: [&str; 4] = ["hevc_nvenc", "hevc_qsv", "hevc_amf", "hevc_videotoolbox"];
const TRIED: VideoFormat = VideoFormat {
    width: 1920,
    height: 1080,
    frame_rate: FrameRate::FPS_30,
    encoding: Encoding {
        container: domain::Container::Mov,
        codec: VideoCodec::H264,
        video_bit_rate: 12_000_000,
        sample_rate: 48_000,
        range: DynamicRange::Sdr,
    },
};

pub(crate) const fn tags(
    range: DynamicRange,
) -> (
    color::Space,
    color::Primaries,
    color::TransferCharacteristic,
) {
    use color::{Primaries, Space, TransferCharacteristic as Transfer};
    match range {
        DynamicRange::Sdr => (Space::BT709, Primaries::BT709, Transfer::BT709),
        DynamicRange::Hlg => (Space::BT2020NCL, Primaries::BT2020, Transfer::ARIB_STD_B67),
        DynamicRange::Pq => (Space::BT2020NCL, Primaries::BT2020, Transfer::SMPTE2084),
    }
}

pub(crate) type Opened = (ffmpeg::encoder::video::Encoder, &'static str, Rational);

struct Recipe {
    encoders: &'static [&'static str],
    profile: Option<&'static str>,
    pixel: Pixel,
}

const fn intermediate(
    encoders: &'static [&'static str],
    profile: &'static str,
    pixel: Pixel,
) -> Recipe {
    Recipe {
        encoders,
        profile: Some(profile),
        pixel,
    }
}

const fn delivery(encoders: &'static [&'static str], pixel: Pixel) -> Recipe {
    Recipe {
        encoders,
        profile: None,
        pixel,
    }
}

const fn recipe(codec: VideoCodec) -> Recipe {
    const PRORES: &[&str] = &["prores_ks"];
    const DNXHR: &[&str] = &["dnxhd"];
    match codec {
        VideoCodec::H264 => delivery(&H264, Pixel::NV12),
        VideoCodec::H265 => delivery(&H265, Pixel::NV12),
        VideoCodec::H265TenBits => delivery(&H265_TEN_BITS, Pixel::P010LE),
        VideoCodec::ProRes(kind) => match kind {
            ProRes::Proxy => intermediate(PRORES, "proxy", Pixel::YUV422P10LE),
            ProRes::Lt => intermediate(PRORES, "lt", Pixel::YUV422P10LE),
            ProRes::Standard => intermediate(PRORES, "standard", Pixel::YUV422P10LE),
            ProRes::Hq => intermediate(PRORES, "hq", Pixel::YUV422P10LE),
            ProRes::FourFours => intermediate(PRORES, "4444", Pixel::YUV444P10LE),
        },
        VideoCodec::DnxHr(kind) => match kind {
            DnxHr::Lb => intermediate(DNXHR, "dnxhr_lb", Pixel::YUV422P),
            DnxHr::Sq => intermediate(DNXHR, "dnxhr_sq", Pixel::YUV422P),
            DnxHr::Hq => intermediate(DNXHR, "dnxhr_hq", Pixel::YUV422P),
            DnxHr::Hqx => intermediate(DNXHR, "dnxhr_hqx", Pixel::YUV422P10LE),
            DnxHr::FourFours => intermediate(DNXHR, "dnxhr_444", Pixel::YUV444P10LE),
        },
    }
}

pub const fn pixels(encoding: &Encoding) -> Pixels {
    match (encoding.container, encoding.codec) {
        (domain::Container::Images | domain::Container::Image, _) => Pixels::Colors,
        (_, VideoCodec::H264 | VideoCodec::H265) => Pixels::Nv12,
        _ => Pixels::TenBitSignal,
    }
}

pub fn working_codecs() -> Vec<VideoCodec> {
    if ffmpeg::init().is_err() {
        return Vec::new();
    }
    let opens = |codec: &VideoCodec| {
        let encoding = Encoding {
            codec: *codec,
            ..TRIED.encoding
        };
        open_video(VideoFormat { encoding, ..TRIED }).is_ok()
    };
    VideoCodec::ALL.into_iter().filter(opens).collect()
}

fn pixel_for(name: &str, usual: Pixel) -> Pixel {
    if name == "libkvazaar" {
        Pixel::YUV420P
    } else {
        usual
    }
}

pub(crate) fn open_video(format: VideoFormat) -> Result<Opened, MediaError> {
    let mut last = ffmpeg::Error::EncoderNotFound;
    let recipe = recipe(format.encoding.codec);
    for name in recipe.encoders {
        match open_proven(name, format, &recipe) {
            Ok(encoder) => {
                tracing::info!(name, "video encoder opened");
                return Ok((encoder, name, rate(format).invert()));
            }
            Err(error) => {
                tracing::debug!(name, %error, "video encoder not available");
                last = error;
            }
        }
    }
    Err(failed("open a video encoder")(last))
}

fn open_proven(
    name: &str,
    format: VideoFormat,
    recipe: &Recipe,
) -> Result<ffmpeg::encoder::video::Encoder, ffmpeg::Error> {
    if fails_only_when_encoding(name) {
        encode_one_frame(open_named(name, format, recipe)?)?;
    }
    open_named(name, format, recipe)
}

fn fails_only_when_encoding(name: &str) -> bool {
    name.ends_with("_mf")
}

fn encode_one_frame(mut encoder: ffmpeg::encoder::video::Encoder) -> Result<(), ffmpeg::Error> {
    let mut frame = ffmpeg::frame::Video::new(encoder.format(), encoder.width(), encoder.height());
    for plane in 0..frame.planes() {
        frame.data_mut(plane).fill(0);
    }
    frame.set_pts(Some(0));
    encoder.send_frame(&frame)?;
    encoder.send_eof()?;
    encoder.receive_packet(&mut ffmpeg::Packet::empty())
}

fn rate(format: VideoFormat) -> Rational {
    let part = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    Rational(part(format.frame_rate.num()), part(format.frame_rate.den()))
}

fn open_named(
    name: &str,
    format: VideoFormat,
    recipe: &Recipe,
) -> Result<ffmpeg::encoder::video::Encoder, ffmpeg::Error> {
    let found = ffmpeg::encoder::find_by_name(name).ok_or(ffmpeg::Error::EncoderNotFound)?;
    let mut context = codec::context::Context::new_with_codec(found);
    let mut options = Dictionary::new();
    if let Some(profile) = recipe.profile {
        options.set("profile", profile);
        context.set_threading(threading::Config::kind(threading::Type::Slice));
    }
    if name == "hevc_mf" {
        options.set("hw_encoding", "1");
    }
    let mut encoder = context.encoder().video()?;
    encoder.set_width(format.width);
    encoder.set_height(format.height);
    encoder.set_format(pixel_for(name, recipe.pixel));
    encoder.set_time_base(rate(format).invert());
    encoder.set_frame_rate(Some(rate(format)));
    if recipe.profile.is_none() {
        let bit_rate = format.encoding.video_bit_rate;
        encoder.set_bit_rate(bit_rate);
        encoder.set_max_bit_rate(bit_rate * 3 / 2);
        encoder.set_gop(60);
        encoder.set_max_b_frames(0);
    }
    let (space, primaries, transfer) = tags(format.encoding.range);
    encoder.set_colorspace(space);
    encoder.set_color_range(color::Range::MPEG);
    encoder.set_color_primaries(primaries);
    encoder.set_color_transfer_characteristic(transfer);
    encoder.set_flags(codec::Flags::GLOBAL_HEADER);
    encoder.open_as_with(found, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_encoder_taken_as_working_encodes_a_frame() {
        ffmpeg::init().unwrap();
        for codec in VideoCodec::ALL {
            let encoding = Encoding {
                codec,
                ..TRIED.encoding
            };
            let format = VideoFormat { encoding, ..TRIED };
            let recipe = recipe(codec);
            for name in recipe.encoders {
                let opened = open_proven(name, format, &recipe);
                println!("{codec:?} {name}: {:?}", opened.as_ref().err());
                if let Ok(encoder) = opened {
                    assert_eq!(encode_one_frame(encoder), Ok(()), "{codec:?} {name}");
                }
            }
        }
    }
}
