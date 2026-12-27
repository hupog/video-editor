use crate::probe::rotation;
use crate::{failed, next_packet, open, origin, seek, to_time};
use domain::{MediaError, Thumbnail, TimeCode};
use ffmpeg::format::Pixel;
use ffmpeg::software::scaling;
use ffmpeg::util::color;
use ffmpeg_next as ffmpeg;
use std::collections::VecDeque;
use std::path::Path;

const DECODER_THREADS: usize = 4;
const MAX_SIDE: u32 = 8192;
const REWOUND_BYTES: usize = 192 << 20;
const REWIND_STEP: TimeCode = TimeCode::from_millis(500);
const SEEK_AHEAD: TimeCode = TimeCode::from_millis(2000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Eight,
    Ten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMatrix {
    Bt601,
    Bt709,
    Bt2020,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Sdr,
    Hlg,
    Pq,
}

pub(crate) fn is_hdr(transfer: color::TransferCharacteristic) -> bool {
    transfer_of(transfer) != Transfer::Sdr
}

fn transfer_of(transfer: color::TransferCharacteristic) -> Transfer {
    match transfer {
        color::TransferCharacteristic::ARIB_STD_B67 => Transfer::Hlg,
        color::TransferCharacteristic::SMPTE2084 => Transfer::Pq,
        _ => Transfer::Sdr,
    }
}

pub struct Picture {
    frame: ffmpeg::frame::Video,
    pub time: TimeCode,
    pub depth: Depth,
    pub matrix: ColorMatrix,
    pub transfer: Transfer,
    pub full_range: bool,
    pub transparent: bool,
}

impl Picture {
    pub fn width(&self) -> u32 {
        self.frame.width()
    }

    pub fn height(&self) -> u32 {
        self.frame.height()
    }

    pub fn plane(&self, index: usize) -> &[u8] {
        self.frame.data(index)
    }

    pub fn stride(&self, index: usize) -> usize {
        self.frame.stride(index)
    }

    fn bytes(&self) -> usize {
        (0..self.frame.planes())
            .map(|index| self.frame.data(index).len())
            .sum()
    }
}

#[derive(Default)]
struct Rewound {
    earlier: VecDeque<Picture>,
    bytes: usize,
    until: Option<TimeCode>,
}

impl Rewound {
    fn keep(&mut self, picture: Picture) {
        self.bytes += picture.bytes();
        self.earlier.push_back(picture);
        while self.bytes > REWOUND_BYTES && self.earlier.len() > 1 {
            self.bytes -= self
                .earlier
                .pop_front()
                .map_or(0, |picture| picture.bytes());
        }
    }

    fn take_at(&mut self, time: TimeCode) -> Option<Picture> {
        while let Some(picture) = self.earlier.pop_back() {
            self.bytes -= picture.bytes();
            if picture.time <= time {
                return Some(picture);
            }
            self.until = Some(picture.time);
        }
        None
    }
}

pub struct VideoReader {
    input: ffmpeg::format::context::Input,
    index: usize,
    base: ffmpeg::Rational,
    origin: TimeCode,
    rotation: i32,
    decoder: ffmpeg::decoder::Video,
    current: Option<Picture>,
    next: Option<Picture>,
    draining: bool,
    rewound: Rewound,
    reach: TimeCode,
}

impl VideoReader {
    pub fn open(path: &Path) -> Result<Self, MediaError> {
        Self::open_with_threads(path, DECODER_THREADS)
    }

    pub fn open_with_threads(path: &Path, threads: usize) -> Result<Self, MediaError> {
        let input = open(path)?;
        let stream = input
            .streams()
            .best(ffmpeg::media::Type::Video)
            .ok_or_else(|| MediaError::Unsupported(path.display().to_string()))?;
        let mut context = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
            .map_err(failed("read the video format"))?;
        context.set_threading(ffmpeg::threading::Config {
            kind: ffmpeg::threading::Type::Frame,
            count: threads,
        });
        let decoder = context
            .decoder()
            .video()
            .map_err(failed("start the video decoder"))?;
        Ok(Self {
            index: stream.index(),
            base: stream.time_base(),
            origin: origin(&input),
            rotation: rotation(&stream),
            decoder,
            current: None,
            next: None,
            draining: false,
            rewound: Rewound::default(),
            reach: TimeCode::ZERO,
            input,
        })
    }

    pub const fn rotation(&self) -> i32 {
        self.rotation
    }

    pub const fn current(&self) -> Option<&Picture> {
        self.current.as_ref()
    }

    pub fn upright_within(&self, side: u16) -> Result<Option<Thumbnail>, MediaError> {
        let Some(picture) = self.current() else {
            return Ok(None);
        };
        let side = u32::from(side);
        let (width, height) = if self.rotation() % 180 == 0 {
            (picture.width(), picture.height())
        } else {
            (picture.height(), picture.width())
        };
        let height = (height * side / width.max(height).max(1)).max(2) / 2 * 2;
        upright(picture, self.rotation(), height).map(Some)
    }

    pub fn picture_at(&mut self, time: TimeCode) -> Result<Option<&Picture>, MediaError> {
        let position = self
            .next
            .as_ref()
            .or(self.current.as_ref())
            .map(|picture| picture.time);
        let behind = self
            .current
            .as_ref()
            .is_some_and(|picture| time < picture.time);
        let far_ahead = position.map_or(time > SEEK_AHEAD, |at| time - at > SEEK_AHEAD);
        if let Some(until) = self.rewound.until {
            if !behind && time < until {
                return Ok(self.current.as_ref());
            }
            if !behind {
                self.jump(time)?;
            }
        }
        if behind {
            let step = self
                .current
                .as_ref()
                .is_some_and(|picture| picture.time - time <= REWIND_STEP);
            if step {
                return self.rewind(time);
            }
            self.jump(time)?;
        } else if !self.draining && far_ahead {
            self.jump(time)?;
        }
        self.advance(time)
    }

    pub fn thumbnail_at(
        &mut self,
        time: TimeCode,
        height: u32,
    ) -> Result<Option<Thumbnail>, MediaError> {
        self.picture_near(time)?;
        let picture = self.current();
        picture
            .map(|picture| upright(picture, self.rotation, height))
            .transpose()
    }

    fn picture_near(&mut self, time: TimeCode) -> Result<(), MediaError> {
        let is_behind = self.current().is_some_and(|picture| time < picture.time);
        if is_behind || self.rewound.until.is_some() {
            self.jump(time)?;
        }
        match self.current().map(|picture| picture.time) {
            None => self.picture_at(time)?,
            Some(shown) if (time - shown) + (time - shown) <= self.reach => self.advance(time)?,
            Some(_) => {
                self.jump(time)?;
                self.current = self.decode()?;
                let first = self.current().map_or(time, |picture| picture.time);
                self.reach = self.reach.max(time - first);
                self.advance(time)?
            }
        };
        Ok(())
    }

    fn advance(&mut self, time: TimeCode) -> Result<Option<&Picture>, MediaError> {
        loop {
            if self.next.is_none() {
                self.next = self.decode()?;
            }
            match &self.next {
                Some(next) if next.time <= time || self.current.is_none() => {
                    self.current = self.next.take();
                }
                _ => return Ok(self.current.as_ref()),
            }
        }
    }

    fn rewind(&mut self, time: TimeCode) -> Result<Option<&Picture>, MediaError> {
        self.rewound.until = self.current.as_ref().map(|picture| picture.time);
        if let Some(picture) = self.rewound.take_at(time) {
            self.current = Some(picture);
            return Ok(self.current.as_ref());
        }
        self.jump(time)?;
        while let Some(picture) = self.decode()? {
            if picture.time > time && !self.rewound.earlier.is_empty() {
                self.rewound.until = Some(picture.time);
                break;
            }
            self.rewound.keep(picture);
        }
        self.rewound.until = self.rewound.until.or(Some(TimeCode::from_ticks(i64::MAX)));
        let first = self.rewound.earlier.front().map(|picture| picture.time);
        let reached = first.map_or(time, |first| first.max(time));
        self.current = self.rewound.take_at(reached);
        Ok(self.current.as_ref())
    }

    pub fn next_picture(&mut self) -> Result<Option<&Picture>, MediaError> {
        self.current = match self.next.take() {
            Some(picture) => Some(picture),
            None => self.decode()?,
        };
        Ok(self.current.as_ref())
    }

    fn jump(&mut self, time: TimeCode) -> Result<(), MediaError> {
        seek(&mut self.input, time + self.origin)?;
        self.decoder.flush();
        self.current = None;
        self.next = None;
        self.draining = false;
        self.rewound = Rewound::default();
        Ok(())
    }

    fn decode(&mut self) -> Result<Option<Picture>, MediaError> {
        let mut frame = ffmpeg::frame::Video::empty();
        loop {
            match self.decoder.receive_frame(&mut frame) {
                Ok(()) => return self.picture(frame).map(Some),
                Err(ffmpeg::Error::Eof) => return Ok(None),
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {}
                Err(error) => return Err(failed("decode the video")(error)),
            }
            if self.draining {
                return Ok(None);
            }
            self.feed()?;
        }
    }

    fn feed(&mut self) -> Result<(), MediaError> {
        let packet = loop {
            match next_packet(&mut self.input) {
                Ok(packet) if packet.stream() == self.index => break packet,
                Ok(_) => {}
                Err(ffmpeg::Error::Eof) => {
                    self.draining = true;
                    return self
                        .decoder
                        .send_eof()
                        .map_err(failed("finish decoding the video"));
                }
                Err(error) => return Err(failed("read the file")(error)),
            }
        };
        match self.decoder.send_packet(&packet) {
            Ok(()) => Ok(()),
            Err(ffmpeg::Error::InvalidData) => {
                tracing::warn!("skipped a damaged video packet");
                Ok(())
            }
            Err(error) => Err(failed("decode the video")(error)),
        }
    }

    fn picture(&self, frame: ffmpeg::frame::Video) -> Result<Picture, MediaError> {
        let timestamp = frame.timestamp().or(frame.pts()).unwrap_or(0);
        let matrix = matrix_of(&frame);
        let transfer = transfer_of(frame.color_transfer_characteristic());
        let source = frame.format();
        let from_rgb = frame.color_space() == color::Space::RGB;
        let full_range =
            !from_rgb && frame.color_range() == color::Range::JPEG || source == Pixel::YUVJ420P;
        let transparent = source == Pixel::PAL8
            || source
                .descriptor()
                .is_some_and(|format| matches!(format.nb_components(), 2 | 4));
        let depth = match source {
            Pixel::YUV420P | Pixel::YUVJ420P => Depth::Eight,
            _ if transfer != Transfer::Sdr || is_deep(source) => Depth::Ten,
            _ => Depth::Eight,
        };
        let native = matches!(
            source,
            Pixel::YUV420P | Pixel::YUVJ420P | Pixel::YUV420P10LE
        );
        let fits = frame.width().max(frame.height()) <= MAX_SIDE;
        let top_down = (0..frame.planes()).all(|index| i32::try_from(frame.stride(index)).is_ok());
        let frame = if native && fits && top_down {
            frame
        } else {
            convert(&frame, depth, transparent)?
        };
        Ok(Picture {
            time: to_time(timestamp, self.base) - self.origin,
            frame,
            depth,
            matrix,
            transfer,
            full_range,
            transparent,
        })
    }
}

fn is_deep(format: Pixel) -> bool {
    let Some(about) = format.descriptor() else {
        return false;
    };
    let shared = i32::from(about.log2_chroma_w() + about.log2_chroma_h());
    let eight_bits = match about.nb_components() {
        1 => 8,
        2 => 16,
        3 => 8 + (16 >> shared),
        _ => 16 + (16 >> shared),
    };
    about.bits_per_pixel() > eight_bits
}

fn convert(
    frame: &ffmpeg::frame::Video,
    depth: Depth,
    transparent: bool,
) -> Result<ffmpeg::frame::Video, MediaError> {
    let target = match depth {
        Depth::Eight if transparent => Pixel::YUVA420P,
        Depth::Ten if transparent => Pixel::YUVA420P10LE,
        Depth::Eight => Pixel::YUV420P,
        Depth::Ten => Pixel::YUV420P10LE,
    };
    let (format, width, height) = (frame.format(), frame.width(), frame.height());
    let (wide, high) = fitted(width, height);
    let convert = failed("convert the pixel format");
    let mut scaler = scaling::Context::get(
        format,
        width,
        height,
        target,
        wide,
        high,
        scaling::Flags::BILINEAR,
    )
    .map_err(&convert)?;
    let mut output = ffmpeg::frame::Video::empty();
    scaler.run(frame, &mut output).map_err(convert)?;
    Ok(output)
}

fn fitted(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return (width, height);
    }
    let scaled = |side: u32| (side.div_ceil(2) * MAX_SIDE / longest * 2).clamp(2, MAX_SIDE);
    (scaled(width), scaled(height))
}

fn upright(picture: &Picture, rotation: i32, height: u32) -> Result<Thumbnail, MediaError> {
    let sideways = rotation % 180 != 0;
    let (width, full) = (picture.width(), picture.height());
    let shown = if sideways {
        (full, width)
    } else {
        (width, full)
    };
    let small = (shown.0 * height / shown.1.max(1))
        .max(2)
        .next_multiple_of(2);
    let target = if sideways {
        (height, small)
    } else {
        (small, height)
    };
    let mut scaler = scaling::Context::get(
        picture.frame.format(),
        width,
        full,
        Pixel::RGBA,
        target.0,
        target.1,
        scaling::Flags::AREA,
    )
    .map_err(failed("prepare a thumbnail"))?;
    let mut output = ffmpeg::frame::Video::empty();
    scaler
        .run(&picture.frame, &mut output)
        .map_err(failed("draw a thumbnail"))?;
    let (columns, rows) = (target.0 as usize, target.1 as usize);
    let (data, stride) = (output.data(0), output.stride(0));
    let pixel = |x: usize, y: usize| {
        let (x, y) = match rotation {
            90 => (y, rows - 1 - x),
            180 => (columns - 1 - x, rows - 1 - y),
            270 => (columns - 1 - y, x),
            _ => (x, y),
        };
        &data[y * stride + x * 4..y * stride + x * 4 + 4]
    };
    let rgba = (0..height as usize)
        .flat_map(|y| (0..small as usize).flat_map(move |x| pixel(x, y).iter().copied()))
        .collect();
    Ok(Thumbnail {
        width: small,
        height,
        rgba,
    })
}

fn matrix_of(frame: &ffmpeg::frame::Video) -> ColorMatrix {
    match frame.color_space() {
        color::Space::BT2020NCL | color::Space::BT2020CL => ColorMatrix::Bt2020,
        color::Space::BT709 => ColorMatrix::Bt709,
        color::Space::Unspecified if frame.width().min(frame.height()) >= 720 => ColorMatrix::Bt709,
        _ => ColorMatrix::Bt601,
    }
}
