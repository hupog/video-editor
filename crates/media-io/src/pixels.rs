use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;

const HALF: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixels {
    Nv12,
    TenBitSignal,
    Colors,
}

type Wide = [u16; 4];

fn average(pixels: &[Wide], channel: usize) -> u16 {
    let sum: u32 = pixels.iter().map(|pixel| u32::from(pixel[channel])).sum();
    let count = u32::try_from(pixels.len()).unwrap_or(1).max(1);
    u16::try_from((sum + count / 2) / count).unwrap_or(u16::MAX)
}

fn put(to: &mut [u8], values: impl Iterator<Item = u16>) {
    for (to, value) in to.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        *to = value.to_le_bytes();
    }
}

const fn eight(level: u16) -> u8 {
    let rounded = (level + 2) / 4;
    if rounded > 255 {
        255
    } else {
        rounded.to_le_bytes()[0]
    }
}

fn rows<'a>(
    frame: &'a mut ffmpeg::frame::Video,
    plane: usize,
) -> impl Iterator<Item = &'a mut [u8]> {
    let stride = frame.stride(plane).max(1);
    frame.data_mut(plane).chunks_mut(stride)
}

fn quads<'a>(pair: &'a [Wide], width: usize, column: usize) -> [&'a [Wide]; 2] {
    let (first, second) = pair.split_at(width);
    let second = if second.is_empty() { first } else { second };
    [first, second].map(|row| &row[column * HALF..column * HALF + HALF])
}

pub(crate) fn planar(
    pixels: &[Wide],
    (width, height): (u32, u32),
    format: Pixel,
) -> ffmpeg::frame::Video {
    let mut frame = ffmpeg::frame::Video::new(format, width, height);
    let across = width as usize;
    let lines = || pixels.chunks_exact(across);
    if format == Pixel::RGB24 {
        for (to, from) in rows(&mut frame, 0).zip(lines()) {
            for (to, from) in to.as_chunks_mut::<3>().0.iter_mut().zip(from) {
                *to = [0, 1, 2].map(|channel| from[channel].to_le_bytes()[0]);
            }
        }
        return frame;
    }
    if format == Pixel::P010LE {
        for (to, from) in rows(&mut frame, 0).zip(lines()) {
            put(to, from.iter().map(|pixel| pixel[0] << 6));
        }
        for (to, pair) in rows(&mut frame, 1).zip(pixels.chunks(across * HALF)) {
            let values = (0..across / HALF).flat_map(|column| {
                let near = quads(pair, across, column);
                [1, 2].map(|channel| {
                    let both = near.map(|row| u32::from(average(row, channel)));
                    let level = (both[0] + both[1]).div_ceil(2);
                    u16::try_from(level).unwrap_or(0) << 6
                })
            });
            put(to, values);
        }
        return frame;
    }
    let is_wide = format != Pixel::YUV422P;
    let is_full = format == Pixel::YUV444P10LE;
    for channel in 0..3 {
        let is_whole = channel == 0 || is_full;
        for (to, from) in rows(&mut frame, channel).zip(lines()) {
            let step = if is_whole { 1 } else { HALF };
            let values = from.chunks(step).map(|near| average(near, channel));
            if is_wide {
                put(to, values);
            } else {
                for (to, value) in to.iter_mut().zip(values) {
                    *to = eight(value);
                }
            }
        }
    }
    frame
}
