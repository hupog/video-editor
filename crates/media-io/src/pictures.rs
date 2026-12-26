use crate::failed;
use crate::pixels::planar;
use domain::MediaError;
use ffmpeg::format::Pixel;
use ffmpeg::util::color;
use ffmpeg::{codec, threading};
use ffmpeg_next as ffmpeg;
use std::path::{Path, PathBuf};

fn unwritable(error: std::io::Error) -> MediaError {
    MediaError::Failed {
        context: "save the pictures".into(),
        source: Box::new(error),
    }
}

pub struct PictureWriter {
    encoder: ffmpeg::encoder::video::Encoder,
    size: (u32, u32),
    target: PathBuf,
    partial: PathBuf,
    is_folder: bool,
    sent: i64,
    written: usize,
    finished: bool,
}

fn partial(target: &Path) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let mut free = target.with_file_name(format!("{name}.partial"));
    let mut copy = 2;
    while free.exists() {
        free = target.with_file_name(format!("{name}.partial-{copy}"));
        copy += 1;
    }
    free
}

impl PictureWriter {
    pub fn folder(target: &Path, size: (u32, u32)) -> Result<Self, MediaError> {
        let mut writer = Self::open(target, size, true)?;
        let created = std::fs::create_dir(&writer.partial);
        writer.finished = created.is_err();
        created.map_err(unwritable)?;
        Ok(writer)
    }

    pub fn single(target: &Path, size: (u32, u32)) -> Result<Self, MediaError> {
        Self::open(target, size, false)
    }

    fn open(target: &Path, size: (u32, u32), is_folder: bool) -> Result<Self, MediaError> {
        ffmpeg::init().map_err(failed("start the media library"))?;
        let open = failed("open the picture encoder");
        let found = ffmpeg::encoder::find(codec::Id::PNG)
            .ok_or(ffmpeg::Error::EncoderNotFound)
            .map_err(&open)?;
        let mut context = codec::context::Context::new_with_codec(found);
        context.set_threading(threading::Config::kind(threading::Type::Frame));
        let encoder = context
            .encoder()
            .video()
            .and_then(|mut encoder| {
                encoder.set_width(size.0);
                encoder.set_height(size.1);
                encoder.set_format(Pixel::RGB24);
                encoder.set_time_base((1, 25));
                encoder.set_color_range(color::Range::JPEG);
                encoder.set_color_primaries(color::Primaries::BT709);
                encoder
                    .set_color_transfer_characteristic(color::TransferCharacteristic::IEC61966_2_1);
                encoder.open_as(found)
            })
            .map_err(open)?;
        Ok(Self {
            encoder,
            size,
            target: target.to_owned(),
            partial: partial(target),
            is_folder,
            sent: 0,
            written: 0,
            finished: false,
        })
    }

    pub fn write(&mut self, pixels: &[[u16; 4]]) -> Result<(), MediaError> {
        let mut frame = planar(pixels, self.size, Pixel::RGB24);
        frame.set_color_range(color::Range::JPEG);
        frame.set_color_primaries(color::Primaries::BT709);
        frame.set_color_transfer_characteristic(color::TransferCharacteristic::IEC61966_2_1);
        frame.set_pts(Some(self.sent));
        self.sent += 1;
        self.encoder
            .send_frame(&frame)
            .map_err(failed("encode the picture"))?;
        self.save()
    }

    fn save(&mut self) -> Result<(), MediaError> {
        let mut packet = ffmpeg::Packet::empty();
        while self.encoder.receive_packet(&mut packet).is_ok() {
            self.written += 1;
            let path = if self.is_folder {
                let name = self.target.file_name().unwrap_or_default();
                let name = format!("{}_{:06}.png", name.to_string_lossy(), self.written);
                self.partial.join(name)
            } else {
                self.partial.clone()
            };
            std::fs::write(path, packet.data().unwrap_or_default()).map_err(unwritable)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), MediaError> {
        self.encoder
            .send_eof()
            .map_err(failed("finish the pictures"))?;
        self.save()?;
        std::fs::rename(&self.partial, &self.target).map_err(unwritable)?;
        self.finished = true;
        Ok(())
    }
}

impl Drop for PictureWriter {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let removed = if self.is_folder {
            std::fs::remove_dir_all(&self.partial)
        } else {
            std::fs::remove_file(&self.partial)
        };
        if let Err(error) = removed
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "unfinished pictures could not be removed");
        }
    }
}
