use crate::manual;
use crate::mapping::invalid;
use contracts::{
    DynamicRangeDto, ExportSettingsDto, FileFormatDto, FrameRateDto, Preset, QualityDto, Result,
};
use domain::{
    Asset, Canvas, Container, DnxHr, DynamicRange, EditCommand, Encoding, FrameRate, ProRes,
    TimeCode, TimeRange, Timeline, VideoCodec,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const REFERENCE_PIXELS: u64 = 1920 * 1080;
const REFERENCE_RATE: u64 = 30;

pub(crate) fn frame_rate(rate: FrameRateDto) -> FrameRate {
    let (num, den) = rate.fraction();
    FrameRate::new(num, den).unwrap_or(FrameRate::FPS_30)
}

pub(crate) fn asked_canvas(text: &str, current: Canvas) -> std::result::Result<Canvas, String> {
    let wrong = || "text must be WIDTHxHEIGHT, @FPS or both, such as 1920x804@24".to_owned();
    let (size, rate) = text.split_once('@').unwrap_or((text, ""));
    let mut canvas = current;
    if !size.trim().is_empty() {
        let sides = size.split_once('x').ok_or_else(wrong)?;
        let number = |side: &str| side.trim().parse().map_err(|_| wrong());
        canvas = canvas.with_size(number(sides.0)?, number(sides.1)?);
    }
    if !rate.trim().is_empty() {
        let known = FrameRateDto::ALL.map(FrameRateDto::name).join(", ");
        let rate = FrameRateDto::named(rate).ok_or(format!("the frame rate is one of {known}"))?;
        canvas.frame_rate = frame_rate(rate);
    }
    if canvas == current && text.trim().is_empty() {
        return Err(wrong());
    }
    Ok(canvas)
}

pub(crate) const fn codec(file: FileFormatDto) -> Option<VideoCodec> {
    Some(match file {
        FileFormatDto::H264 => VideoCodec::H264,
        FileFormatDto::H265 => VideoCodec::H265,
        FileFormatDto::H265TenBits => VideoCodec::H265TenBits,
        FileFormatDto::ProResProxy => VideoCodec::ProRes(ProRes::Proxy),
        FileFormatDto::ProResLt => VideoCodec::ProRes(ProRes::Lt),
        FileFormatDto::ProRes422 => VideoCodec::ProRes(ProRes::Standard),
        FileFormatDto::ProResHq => VideoCodec::ProRes(ProRes::Hq),
        FileFormatDto::ProRes4444 => VideoCodec::ProRes(ProRes::FourFours),
        FileFormatDto::DnxhrLb => VideoCodec::DnxHr(DnxHr::Lb),
        FileFormatDto::DnxhrSq => VideoCodec::DnxHr(DnxHr::Sq),
        FileFormatDto::DnxhrHq => VideoCodec::DnxHr(DnxHr::Hq),
        FileFormatDto::DnxhrHqx => VideoCodec::DnxHr(DnxHr::Hqx),
        FileFormatDto::Dnxhr444 => VideoCodec::DnxHr(DnxHr::FourFours),
        FileFormatDto::Wav
        | FileFormatDto::Aac
        | FileFormatDto::PngSequence
        | FileFormatDto::Still => return None,
    })
}

const fn container(file: FileFormatDto) -> Container {
    match file {
        FileFormatDto::H264 | FileFormatDto::H265 | FileFormatDto::H265TenBits => Container::Mp4,
        FileFormatDto::Wav => Container::Wav,
        FileFormatDto::Aac => Container::M4a,
        FileFormatDto::PngSequence => Container::Images,
        FileFormatDto::Still => Container::Image,
        FileFormatDto::ProResProxy
        | FileFormatDto::ProResLt
        | FileFormatDto::ProRes422
        | FileFormatDto::ProResHq
        | FileFormatDto::ProRes4444
        | FileFormatDto::DnxhrLb
        | FileFormatDto::DnxhrSq
        | FileFormatDto::DnxhrHq
        | FileFormatDto::DnxhrHqx
        | FileFormatDto::Dnxhr444 => Container::Mov,
    }
}

pub(crate) struct Delivery<'a> {
    pub(crate) settings: ExportSettingsDto,
    pub(crate) preset: Option<&'a Preset>,
}

impl Delivery<'_> {
    pub(crate) fn file(&self) -> FileFormatDto {
        match (self.settings.file, self.preset) {
            (FileFormatDto::H264, Some(preset)) => preset.file,
            (chosen, _) => chosen,
        }
    }

    pub(crate) fn canvas_change(&self, timeline: &Timeline, assets: &[Asset]) -> Vec<EditCommand> {
        let current = *timeline.canvas();
        let size = (current.width, current.height);
        let (width, height) = self
            .settings
            .resolution
            .map_or(size, |resolution| resolution.fitted(size));
        let preset = self
            .preset
            .and_then(|preset| FrameRate::new(preset.frames_per_second, 1).ok());
        let chosen = self.settings.frame_rate.map(frame_rate).or(preset);
        let canvas = Canvas {
            width,
            height,
            frame_rate: chosen.unwrap_or(current.frame_rate),
        };
        if canvas == current {
            return Vec::new();
        }
        manual::change_canvas(timeline, assets, canvas)
    }

    pub(crate) fn encoding(&self, canvas: &Canvas) -> Result<Encoding> {
        let file = self.file();
        let sample_rate = self.settings.sample_rate.unwrap_or(48_000);
        if !ExportSettingsDto::SAMPLE_RATES.contains(&sample_rate) {
            return Err(invalid("the sample rate must be 44100, 48000 or 96000"));
        }
        let usual = self.preset.map(|preset| preset.video_bit_rate);
        Ok(Encoding {
            container: container(file),
            codec: codec(file).unwrap_or_default(),
            video_bit_rate: self.bit_rate(file, canvas, usual)?,
            sample_rate,
            range: self.dynamic_range(file)?,
        })
    }

    fn dynamic_range(&self, file: FileFormatDto) -> Result<DynamicRange> {
        let range = match self.settings.dynamic_range {
            DynamicRangeDto::Sdr => return Ok(DynamicRange::Sdr),
            DynamicRangeDto::Hlg => DynamicRange::Hlg,
            DynamicRangeDto::Pq => DynamicRange::Pq,
        };
        if self.preset.is_some() {
            return Err(invalid(
                "the settings of a platform are not HDR; export without a platform",
            ));
        }
        if !file.carries_hdr() {
            return Err(invalid("HDR needs 10-bit H.265 (h265-10) or ProRes"));
        }
        Ok(range)
    }

    fn bit_rate(
        &self,
        file: FileFormatDto,
        canvas: &Canvas,
        usual: Option<usize>,
    ) -> Result<usize> {
        let usual = usual.unwrap_or(Encoding::default().video_bit_rate);
        let percent = match self.settings.quality {
            QualityDto::Small => 50,
            QualityDto::Usual => 100,
            QualityDto::High => 200,
            QualityDto::BitRate { kilobits } if QualityDto::KILOBITS.contains(&kilobits) => {
                return Ok(kilobits as usize * 1000);
            }
            QualityDto::BitRate { .. } => {
                return Err(invalid("the bit rate must be between 500 and 200000 kb/s"));
            }
        };
        let rate = canvas.frame_rate;
        let pixels = u64::from(canvas.width) * u64::from(canvas.height);
        let pixels = pixels.max(REFERENCE_PIXELS);
        let frames = (u64::from(rate.num()) / u64::from(rate.den())).max(REFERENCE_RATE);
        let smaller = if file == FileFormatDto::H264 { 100 } else { 60 };
        let scaled = usual as u64 * pixels / REFERENCE_PIXELS * (REFERENCE_RATE + frames)
            / (2 * REFERENCE_RATE)
            * percent
            / 100
            * smaller
            / 100;
        Ok(usize::try_from(scaled).unwrap_or(usual))
    }

    pub(crate) fn range(&self, timeline: &Timeline) -> Result<Option<TimeRange>> {
        let is_still = self.file() == FileFormatDto::Still;
        let whole = (0, timeline.duration().ticks());
        let Some((start, end)) = self.settings.range_ticks.or(is_still.then_some(whole)) else {
            return Ok(None);
        };
        let rate = timeline.canvas().frame_rate;
        let last = rate.nearest_frame(timeline.duration()).max(1);
        let frame = |ticks| {
            rate.nearest_frame(TimeCode::from_ticks(ticks))
                .clamp(0, last)
        };
        let first = if is_still {
            let shown = rate.frame_start(TimeCode::from_ticks(start));
            rate.nearest_frame(shown).clamp(0, last - 1)
        } else {
            frame(start)
        };
        let end = if is_still { first + 1 } else { frame(end) };
        TimeRange::new(rate.time_of_frame(first), rate.time_of_frame(end))
            .map(Some)
            .map_err(|_| invalid("there is nothing between the two marks"))
    }

    pub(crate) fn output(
        &self,
        asked: &Path,
        suffix: Option<&str>,
        taken: &HashSet<PathBuf>,
    ) -> PathBuf {
        let extension = self.file().extension();
        let path = named(asked, suffix, extension);
        let confirmed = self.settings.replaces && self.preset.is_none() && path == *asked;
        if confirmed && !taken.contains(&path) {
            return path;
        }
        unused(&path, extension, taken)
    }
}

fn is_ours(extension: &str) -> bool {
    FileFormatDto::ALL
        .iter()
        .any(|format| format.extension().eq_ignore_ascii_case(extension))
}

fn with_extension(path: &Path, stem: &str, extension: &str) -> PathBuf {
    path.with_file_name(if extension.is_empty() {
        stem.to_owned()
    } else {
        format!("{stem}.{extension}")
    })
}

fn stem_of(path: &Path) -> String {
    let known = path.extension().is_some_and(|found| {
        let found = found.to_string_lossy();
        !found.is_empty() && is_ours(&found)
    });
    let name = if known {
        path.file_stem()
    } else {
        path.file_name()
    };
    name.unwrap_or_default().to_string_lossy().into_owned()
}

fn named(asked: &Path, suffix: Option<&str>, extension: &str) -> PathBuf {
    let same = asked
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension));
    match suffix {
        None if same => asked.to_owned(),
        None => with_extension(asked, &stem_of(asked), extension),
        Some(suffix) => with_extension(asked, &format!("{}-{suffix}", stem_of(asked)), extension),
    }
}

pub(crate) fn unused(path: &Path, extension: &str, taken: &HashSet<PathBuf>) -> PathBuf {
    let stem = stem_of(path);
    let mut free = path.to_owned();
    let mut copy = 2;
    while free.exists() || taken.contains(&free) {
        free = with_extension(path, &format!("{stem} ({copy})"), extension);
        copy += 1;
    }
    free
}
