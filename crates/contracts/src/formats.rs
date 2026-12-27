use crate::model::{LanguageDto, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFormatDto {
    #[default]
    H264,
    H265,
    H265TenBits,
    ProResProxy,
    ProResLt,
    ProRes422,
    ProResHq,
    ProRes4444,
    DnxhrLb,
    DnxhrSq,
    DnxhrHq,
    DnxhrHqx,
    Dnxhr444,
    Wav,
    Aac,
    PngSequence,
    Still,
}

struct Facts {
    slug: &'static str,
    extension: &'static str,
    spanish: &'static str,
    english: &'static str,
}

const fn facts(
    slug: &'static str,
    extension: &'static str,
    spanish: &'static str,
    english: &'static str,
) -> Facts {
    Facts {
        slug,
        extension,
        spanish,
        english,
    }
}

impl FileFormatDto {
    pub const ALL: [Self; 17] = [
        Self::H264,
        Self::H265,
        Self::H265TenBits,
        Self::ProResProxy,
        Self::ProResLt,
        Self::ProRes422,
        Self::ProResHq,
        Self::ProRes4444,
        Self::DnxhrLb,
        Self::DnxhrSq,
        Self::DnxhrHq,
        Self::DnxhrHqx,
        Self::Dnxhr444,
        Self::Wav,
        Self::Aac,
        Self::PngSequence,
        Self::Still,
    ];

    const fn facts(self) -> Facts {
        match self {
            Self::H264 => facts("h264", "mp4", "H.264 (MP4)", "H.264 (MP4)"),
            Self::H265 => facts("h265", "mp4", "H.265 (MP4)", "H.265 (MP4)"),
            Self::H265TenBits => facts(
                "h265-10",
                "mp4",
                "H.265 de 10 bits (MP4)",
                "10-bit H.265 (MP4)",
            ),
            Self::ProResProxy => facts(
                "prores-proxy",
                "mov",
                "ProRes 422 Proxy (MOV)",
                "ProRes 422 Proxy (MOV)",
            ),
            Self::ProResLt => facts(
                "prores-lt",
                "mov",
                "ProRes 422 LT (MOV)",
                "ProRes 422 LT (MOV)",
            ),
            Self::ProRes422 => facts("prores", "mov", "ProRes 422 (MOV)", "ProRes 422 (MOV)"),
            Self::ProResHq => facts(
                "prores-hq",
                "mov",
                "ProRes 422 HQ (MOV)",
                "ProRes 422 HQ (MOV)",
            ),
            Self::ProRes4444 => facts(
                "prores-4444",
                "mov",
                "ProRes 4444 (MOV)",
                "ProRes 4444 (MOV)",
            ),
            Self::DnxhrLb => facts("dnxhr-lb", "mov", "DNxHR LB (MOV)", "DNxHR LB (MOV)"),
            Self::DnxhrSq => facts("dnxhr-sq", "mov", "DNxHR SQ (MOV)", "DNxHR SQ (MOV)"),
            Self::DnxhrHq => facts("dnxhr-hq", "mov", "DNxHR HQ (MOV)", "DNxHR HQ (MOV)"),
            Self::DnxhrHqx => facts("dnxhr-hqx", "mov", "DNxHR HQX (MOV)", "DNxHR HQX (MOV)"),
            Self::Dnxhr444 => facts("dnxhr-444", "mov", "DNxHR 444 (MOV)", "DNxHR 444 (MOV)"),
            Self::Wav => facts("wav", "wav", "Solo sonido (WAV)", "Sound only (WAV)"),
            Self::Aac => facts("aac", "m4a", "Solo sonido (AAC)", "Sound only (AAC)"),
            Self::PngSequence => facts("png", "", "Secuencia de imágenes (PNG)", "Images (PNG)"),
            Self::Still => facts(
                "still",
                "png",
                "Imagen de este momento (PNG)",
                "Picture of this moment (PNG)",
            ),
        }
    }

    pub const fn slug(self) -> &'static str {
        self.facts().slug
    }

    pub const fn extension(self) -> &'static str {
        self.facts().extension
    }

    pub const fn name(self, language: LanguageDto) -> &'static str {
        let facts = self.facts();
        match language {
            LanguageDto::Spanish => facts.spanish,
            LanguageDto::English => facts.english,
        }
    }

    pub const fn has_picture(self) -> bool {
        !matches!(self, Self::Wav | Self::Aac)
    }

    pub const fn has_sound(self) -> bool {
        !matches!(self, Self::PngSequence | Self::Still)
    }

    pub const fn carries_hdr(self) -> bool {
        matches!(
            self,
            Self::H265TenBits
                | Self::ProResProxy
                | Self::ProResLt
                | Self::ProRes422
                | Self::ProResHq
                | Self::ProRes4444
        )
    }

    pub const fn takes_quality(self) -> bool {
        matches!(self, Self::H264 | Self::H265 | Self::H265TenBits)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameRateDto {
    #[serde(rename = "23.976")]
    Fps23976,
    #[serde(rename = "24")]
    Fps24,
    #[serde(rename = "25")]
    Fps25,
    #[serde(rename = "29.97")]
    Fps2997,
    #[serde(rename = "30")]
    Fps30,
    #[serde(rename = "50")]
    Fps50,
    #[serde(rename = "59.94")]
    Fps5994,
    #[serde(rename = "60")]
    Fps60,
}

impl FrameRateDto {
    pub const ALL: [Self; 8] = [
        Self::Fps23976,
        Self::Fps24,
        Self::Fps25,
        Self::Fps2997,
        Self::Fps30,
        Self::Fps50,
        Self::Fps5994,
        Self::Fps60,
    ];

    pub const fn fraction(self) -> (u32, u32) {
        match self {
            Self::Fps23976 => (24_000, 1001),
            Self::Fps24 => (24, 1),
            Self::Fps25 => (25, 1),
            Self::Fps2997 => (30_000, 1001),
            Self::Fps30 => (30, 1),
            Self::Fps50 => (50, 1),
            Self::Fps5994 => (60_000, 1001),
            Self::Fps60 => (60, 1),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Fps23976 => "23.976",
            Self::Fps24 => "24",
            Self::Fps25 => "25",
            Self::Fps2997 => "29.97",
            Self::Fps30 => "30",
            Self::Fps50 => "50",
            Self::Fps5994 => "59.94",
            Self::Fps60 => "60",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        let name = name.trim().replace(',', ".");
        Self::ALL.into_iter().find(|rate| rate.name() == name)
    }

    pub fn frame_ticks(self) -> i64 {
        let (num, den) = self.fraction();
        TICKS_PER_SECOND * i64::from(den) / i64::from(num)
    }

    pub fn of_frame(ticks: i64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|rate| rate.frame_ticks() == ticks)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionDto {
    Hd,
    FullHd,
    Qhd,
    Uhd,
}

impl ResolutionDto {
    pub const ALL: [Self; 4] = [Self::Hd, Self::FullHd, Self::Qhd, Self::Uhd];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hd => "720p",
            Self::FullHd => "1080p",
            Self::Qhd => "1440p",
            Self::Uhd => "4K",
        }
    }

    pub fn fitted(self, (width, height): (u32, u32)) -> (u32, u32) {
        let (long, short) = match self {
            Self::Hd => (1280, 720),
            Self::FullHd => (1920, 1080),
            Self::Qhd => (2560, 1440),
            Self::Uhd => (3840, 2160),
        };
        let (longest, shortest) = (
            u64::from(width.max(height).max(1)),
            u64::from(width.min(height).max(1)),
        );
        let by_long = long * shortest <= short * longest;
        let (to, from) = if by_long {
            (long, longest)
        } else {
            (short, shortest)
        };
        let scaled = |side: u32| {
            let half = (u64::from(side) * to + from) / (from * 2);
            u32::try_from(half * 2).unwrap_or(2).max(2)
        };
        (scaled(width), scaled(height))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityDto {
    Small,
    #[default]
    Usual,
    High,
    BitRate {
        kilobits: u32,
    },
}

impl QualityDto {
    pub const KILOBITS: std::ops::RangeInclusive<u32> = 500..=200_000;

    pub const fn name(self, language: LanguageDto) -> &'static str {
        let (spanish, english) = match self {
            Self::Small => ("Ocupa poco", "Small file"),
            Self::Usual => ("Normal", "Normal"),
            Self::High => ("Alta", "High"),
            Self::BitRate { .. } => ("A medida", "Custom"),
        };
        match language {
            LanguageDto::Spanish => spanish,
            LanguageDto::English => english,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DynamicRangeDto {
    #[default]
    Sdr,
    Hlg,
    Pq,
}

impl DynamicRangeDto {
    pub const ALL: [Self; 3] = [Self::Sdr, Self::Hlg, Self::Pq];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Sdr => "sdr",
            Self::Hlg => "hlg",
            Self::Pq => "pq",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Sdr => "Normal (SDR)",
            Self::Hlg => "HDR (HLG)",
            Self::Pq => "HDR10 (PQ)",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportSettingsDto {
    #[serde(default)]
    pub file: FileFormatDto,
    #[serde(default)]
    pub dynamic_range: DynamicRangeDto,
    #[serde(default)]
    pub resolution: Option<ResolutionDto>,
    #[serde(default)]
    pub frame_rate: Option<FrameRateDto>,
    #[serde(default)]
    pub quality: QualityDto,
    #[serde(default)]
    pub sample_rate: Option<u32>,
    #[serde(default)]
    pub range_ticks: Option<(i64, i64)>,
    #[serde(default)]
    pub replaces: bool,
    #[serde(default)]
    pub replaces_subtitles: bool,
}

impl ExportSettingsDto {
    pub const SAMPLE_RATES: [u32; 3] = [44_100, 48_000, 96_000];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_resolution_keeps_the_shape_and_even_sides() {
        for (canvas, expected) in [
            ((1920, 1080), (3840, 2160)),
            ((1080, 1920), (2160, 3840)),
            ((1080, 1080), (2160, 2160)),
            ((1920, 804), (3840, 1608)),
            ((1440, 1080), (2880, 2160)),
            ((1080, 1350), (2160, 2700)),
        ] {
            assert_eq!(ResolutionDto::Uhd.fitted(canvas), expected);
        }
        assert_eq!(ResolutionDto::Hd.fitted((3840, 1608)), (1280, 536));
        assert_eq!(ResolutionDto::FullHd.fitted((1920, 1080)), (1920, 1080));
    }

    #[test]
    fn a_frame_rate_is_recognized_by_its_frame_and_by_its_name() {
        for rate in FrameRateDto::ALL {
            assert_eq!(FrameRateDto::of_frame(rate.frame_ticks()), Some(rate));
            assert_eq!(FrameRateDto::named(rate.name()), Some(rate));
            let (num, den) = rate.fraction();
            let second = rate.frame_ticks() * i64::from(num);
            assert_eq!(second, TICKS_PER_SECOND * i64::from(den));
        }
        assert_eq!(FrameRateDto::named("29,97"), Some(FrameRateDto::Fps2997));
        assert_eq!(FrameRateDto::named("12"), None);
    }

    #[test]
    fn file_formats_have_different_names_and_only_the_images_lack_an_extension() {
        for format in FileFormatDto::ALL {
            let same = FileFormatDto::ALL.iter();
            let same = same.filter(|other| other.slug() == format.slug());
            assert_eq!(same.count(), 1);
            let is_folder = format == FileFormatDto::PngSequence;
            assert_eq!(format.extension().is_empty(), is_folder);
        }
    }
}
