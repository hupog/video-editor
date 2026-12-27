mod encoders;
mod mastering;
mod measure;
mod pictures;
mod pixels;
mod probe;
mod sound;
mod tag;
mod video;
mod writer;

pub use encoders::{pixels, working_codecs};
pub use pictures::PictureWriter;
pub use pixels::Pixels;
pub use probe::Probe;
pub use sound::{AudioFormat, SoundReader, read_audio, visit_audio};
pub use video::{ColorMatrix, Depth, Picture, Transfer, VideoReader};
pub use writer::{Mp4Writer, Nv12, VideoFormat};

use domain::{MediaError, TICKS_PER_SECOND, TimeCode};
use ffmpeg_next as ffmpeg;
use std::io::ErrorKind;
use std::path::Path;

const SELF_CONTAINED: &str = "mov,matroska,avi,mpegts,mpeg,mpegvideo,m4v,h264,hevc,flv,asf,mxf,dv,\
    mp3,wav,aac,ac3,eac3,flac,ogg,aiff,caf,w64,wv,amr,\
    gif,gif_pipe,apng,image2,png_pipe,jpeg_pipe,webp_anim,webp_pipe,bmp_pipe,tiff_pipe,ppm_pipe,\
    jpegxl_anim,jpegxl_pipe";

pub fn library_version() -> String {
    [
        ("avcodec", ffmpeg::codec::version()),
        ("avformat", ffmpeg::format::version()),
        ("avutil", ffmpeg::util::version()),
    ]
    .map(|(name, version)| {
        let (major, minor, patch) = (version >> 16, version >> 8 & 0xFF, version & 0xFF);
        format!("{name} {major}.{minor}.{patch}")
    })
    .join(", ")
}

fn failed(context: &'static str) -> impl Fn(ffmpeg::Error) -> MediaError {
    move |error| match error {
        ffmpeg::Error::Other {
            errno: ffmpeg::error::ENOSPC,
        } => MediaError::DiskFull,
        error => MediaError::Failed {
            context: context.into(),
            source: Box::new(error),
        },
    }
}

fn unwritable(context: &'static str) -> impl Fn(std::io::Error) -> MediaError {
    move |error| match error.kind() {
        ErrorKind::StorageFull => MediaError::DiskFull,
        _ => MediaError::Failed {
            context: context.into(),
            source: Box::new(error),
        },
    }
}

fn open(path: &Path) -> Result<ffmpeg::format::context::Input, MediaError> {
    ffmpeg::init().map_err(failed("start the media library"))?;
    measure::check(path)?;
    let mut options = ffmpeg::Dictionary::new();
    options.set("format_whitelist", SELF_CONTAINED);
    options.set("pattern_type", "none");
    ffmpeg::format::input_with_dictionary(path, options).map_err(|error| match error {
        ffmpeg::Error::InvalidData
        | ffmpeg::Error::Other {
            errno: ffmpeg::error::EINVAL,
        } => MediaError::Unsupported(path.display().to_string()),
        other => failed("open the file")(other),
    })
}

fn next_packet(
    input: &mut ffmpeg::format::context::Input,
) -> Result<ffmpeg::Packet, ffmpeg::Error> {
    let mut packet = ffmpeg::Packet::empty();
    packet.read(input).map(|()| packet)
}

fn to_time(value: i64, base: ffmpeg::Rational) -> TimeCode {
    let ticks = i128::from(value) * i128::from(base.numerator()) * i128::from(TICKS_PER_SECOND)
        / i128::from(base.denominator().max(1));
    TimeCode::from_ticks(i64::try_from(ticks).unwrap_or(i64::MAX))
}

fn is_cover_art(stream: &ffmpeg::format::stream::Stream<'_>) -> bool {
    stream
        .disposition()
        .contains(ffmpeg::format::stream::Disposition::ATTACHED_PIC)
}

fn origin(input: &ffmpeg::format::context::Input) -> TimeCode {
    input
        .streams()
        .filter(|stream| {
            matches!(
                stream.parameters().medium(),
                ffmpeg::media::Type::Video | ffmpeg::media::Type::Audio
            ) && !is_cover_art(stream)
        })
        .filter_map(|stream| {
            let start = stream.start_time();
            (start != ffmpeg::ffi::AV_NOPTS_VALUE).then(|| to_time(start, stream.time_base()))
        })
        .min()
        .unwrap_or(TimeCode::ZERO)
}

fn seek(input: &mut ffmpeg::format::context::Input, target: TimeCode) -> Result<(), MediaError> {
    let microseconds = target.as_millis() * 1000;
    input
        .seek(microseconds, ..microseconds + 1)
        .or_else(|_| input.seek(microseconds, ..))
        .map_err(failed("move to a position of the file"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_told_apart_from_other_failures() {
        let errno = ffmpeg::error::ENOSPC;
        let full = failed("write")(ffmpeg::Error::Other { errno });
        assert!(matches!(full, MediaError::DiskFull));
        let full = unwritable("save")(ErrorKind::StorageFull.into());
        assert!(matches!(full, MediaError::DiskFull));
        let denied = unwritable("save")(ErrorKind::PermissionDenied.into());
        assert!(matches!(denied, MediaError::Failed { .. }));
    }
}
