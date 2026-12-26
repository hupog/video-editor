use crate::writer::VideoFormat;
use crate::{Pixels, failed};
use domain::{DnxHr, Encoding, FrameRate, MediaError, ProRes, VideoCodec};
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
    },
};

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
    let part = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    let rate = Rational(part(format.frame_rate.num()), part(format.frame_rate.den()));
    let mut last = ffmpeg::Error::EncoderNotFound;
    let bit_rate = format.encoding.video_bit_rate;
    let recipe = recipe(format.encoding.codec);
    for name in recipe.encoders {
        let Some(found) = ffmpeg::encoder::find_by_name(name) else {
            continue;
        };
        let mut context = codec::context::Context::new_with_codec(found);
        let mut options = Dictionary::new();
        if let Some(profile) = recipe.profile {
            options.set("profile", profile);
            context.set_threading(threading::Config::kind(threading::Type::Slice));
        }
        let opened = context.encoder().video().and_then(|mut encoder| {
            encoder.set_width(format.width);
            encoder.set_height(format.height);
            encoder.set_format(pixel_for(name, recipe.pixel));
            encoder.set_time_base(rate.invert());
            encoder.set_frame_rate(Some(rate));
            if recipe.profile.is_none() {
                encoder.set_bit_rate(bit_rate);
                encoder.set_max_bit_rate(bit_rate * 3 / 2);
                encoder.set_gop(60);
                encoder.set_max_b_frames(0);
            }
            encoder.set_colorspace(color::Space::BT709);
            encoder.set_color_range(color::Range::MPEG);
            encoder.set_color_primaries(color::Primaries::BT709);
            encoder.set_color_transfer_characteristic(color::TransferCharacteristic::BT709);
            encoder.set_flags(codec::Flags::GLOBAL_HEADER);
            encoder.open_as_with(found, options)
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
