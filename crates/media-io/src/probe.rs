use crate::measure::check_size;
use crate::video::is_hdr;
use crate::{failed, is_cover_art, open, to_time};
use domain::{FrameRate, MediaError, MediaInfo, MediaKind, MediaProbe, TimeCode};
use ffmpeg::format::stream::Stream;
use ffmpeg_next as ffmpeg;
use std::path::Path;

const MICROSECONDS: ffmpeg::Rational = ffmpeg::Rational(1, 1_000_000);

#[derive(Clone, Copy, Debug, Default)]
pub struct Probe;

impl MediaProbe for Probe {
    fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        let input = open(path)?;
        let has_audio = input
            .streams()
            .any(|stream| stream.parameters().medium() == ffmpeg::media::Type::Audio);
        let container = (input.duration() > 0).then(|| to_time(input.duration(), MICROSECONDS));
        let picture = input
            .streams()
            .best(ffmpeg::media::Type::Video)
            .filter(|stream| !is_cover_art(stream));
        let Some(stream) = picture else {
            if !has_audio {
                return Err(MediaError::Unsupported(path.display().to_string()));
            }
            return Ok(MediaInfo {
                kind: MediaKind::Audio,
                duration: container,
                width: 0,
                height: 0,
                rotation_degrees: 0,
                frame_rate: None,
                has_audio,
                is_hdr: false,
            });
        };
        let decoder = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
            .and_then(|context| context.decoder().video())
            .map_err(failed("read the video format"))?;
        check_size((decoder.width(), decoder.height()))?;
        let still = is_still(&stream, has_audio);
        Ok(MediaInfo {
            kind: if still {
                MediaKind::Image
            } else {
                MediaKind::Video
            },
            duration: if still {
                None
            } else {
                stream_duration(&stream).or(container)
            },
            width: decoder.width(),
            height: decoder.height(),
            rotation_degrees: rotation(&stream),
            frame_rate: frame_rate(&stream).filter(|_| !still),
            has_audio,
            is_hdr: is_hdr(decoder.color_transfer_characteristic()),
        })
    }
}

fn is_still(stream: &Stream<'_>, has_audio: bool) -> bool {
    use ffmpeg::codec::Id;
    !has_audio
        && stream.frames() <= 1
        && matches!(
            stream.parameters().id(),
            Id::PNG | Id::MJPEG | Id::WEBP | Id::BMP | Id::TIFF
        )
}

fn stream_duration(stream: &Stream<'_>) -> Option<TimeCode> {
    (stream.duration() > 0).then(|| to_time(stream.duration(), stream.time_base()))
}

fn frame_rate(stream: &Stream<'_>) -> Option<FrameRate> {
    let rate = stream.avg_frame_rate();
    let part = |value: i32| u32::try_from(value).ok();
    FrameRate::new(part(rate.numerator())?, part(rate.denominator())?).ok()
}

pub(crate) fn rotation(stream: &Stream<'_>) -> i32 {
    let matrix = stream
        .side_data()
        .find(|data| data.kind() == ffmpeg::codec::packet::side_data::Type::DisplayMatrix);
    let Some(matrix) = matrix else {
        return 0;
    };
    let mut cells = matrix
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| i32::from_ne_bytes(*bytes));
    match (cells.next(), cells.next()) {
        (Some(a), Some(b)) if a.unsigned_abs() >= b.unsigned_abs() => {
            if a < 0 {
                180
            } else {
                0
            }
        }
        (Some(_), Some(b)) => {
            if b > 0 {
                90
            } else {
                270
            }
        }
        _ => 0,
    }
}
