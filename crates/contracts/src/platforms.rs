use crate::model::{FormatDto, LanguageDto, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatformDto {
    TikTok,
    InstagramReels,
    YouTubeShorts,
    LinkedIn,
    YouTube,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerDto {
    Mp4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodecDto {
    H264,
}

#[derive(Clone, Copy, Debug)]
pub struct LengthNotice {
    pub over_seconds: i64,
    pub spanish: &'static str,
    pub english: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub slug: &'static str,
    pub format: FormatDto,
    pub frames_per_second: u32,
    pub container: ContainerDto,
    pub codec: VideoCodecDto,
    pub video_bit_rate: usize,
    pub loudness_lufs: f64,
    pub lengths: &'static [LengthNotice],
    pub title_letters: Option<usize>,
    pub text_letters: usize,
    pub hashtags: usize,
}

const VERTICAL: Preset = Preset {
    name: "",
    slug: "",
    format: FormatDto::Vertical,
    frames_per_second: 30,
    container: ContainerDto::Mp4,
    codec: VideoCodecDto::H264,
    video_bit_rate: 12_000_000,
    loudness_lufs: -14.0,
    lengths: &[],
    title_letters: None,
    text_letters: 2200,
    hashtags: 5,
};

const TIKTOK: Preset = Preset {
    name: "TikTok",
    slug: "tiktok",
    lengths: &[LengthNotice {
        over_seconds: 60 * 60,
        spanish: "TikTok no admite vídeos de más de 60 minutos.",
        english: "TikTok does not accept videos longer than 60 minutes.",
    }],
    ..VERTICAL
};

const INSTAGRAM_REELS: Preset = Preset {
    name: "Instagram Reels",
    slug: "reels",
    lengths: &[
        LengthNotice {
            over_seconds: 3 * 60,
            spanish: "Instagram no recomienda los Reels de más de 3 minutos a quien no te sigue.",
            english: "Instagram does not recommend Reels longer than 3 minutes to people who do not follow you.",
        },
        LengthNotice {
            over_seconds: 20 * 60,
            spanish: "Instagram no admite Reels de más de 20 minutos.",
            english: "Instagram does not accept Reels longer than 20 minutes.",
        },
    ],
    ..VERTICAL
};

const YOUTUBE_SHORTS: Preset = Preset {
    name: "YouTube Shorts",
    slug: "shorts",
    lengths: &[LengthNotice {
        over_seconds: 3 * 60,
        spanish: "YouTube no publica como Short un vídeo de más de 3 minutos: saldrá como vídeo normal.",
        english: "YouTube does not publish a video longer than 3 minutes as a Short: it will be a regular video.",
    }],
    title_letters: Some(100),
    text_letters: 5000,
    hashtags: 3,
    ..VERTICAL
};

const LINKEDIN: Preset = Preset {
    name: "LinkedIn",
    slug: "linkedin",
    format: FormatDto::Square,
    lengths: &[
        LengthNotice {
            over_seconds: 10 * 60,
            spanish: "Las páginas de empresa de LinkedIn no admiten vídeos de más de 10 minutos.",
            english: "LinkedIn company pages do not accept videos longer than 10 minutes.",
        },
        LengthNotice {
            over_seconds: 15 * 60,
            spanish: "LinkedIn no admite vídeos de más de 15 minutos.",
            english: "LinkedIn does not accept videos longer than 15 minutes.",
        },
    ],
    text_letters: 3000,
    ..VERTICAL
};

const YOUTUBE: Preset = Preset {
    name: "YouTube",
    slug: "youtube",
    format: FormatDto::Horizontal,
    lengths: &[
        LengthNotice {
            over_seconds: 15 * 60,
            spanish: "YouTube solo admite vídeos de más de 15 minutos si has verificado tu cuenta.",
            english: "YouTube only accepts videos longer than 15 minutes from verified accounts.",
        },
        LengthNotice {
            over_seconds: 12 * 60 * 60,
            spanish: "YouTube no admite vídeos de más de 12 horas.",
            english: "YouTube does not accept videos longer than 12 hours.",
        },
    ],
    ..YOUTUBE_SHORTS
};

impl PlatformDto {
    pub const ALL: [Self; 5] = [
        Self::TikTok,
        Self::InstagramReels,
        Self::YouTubeShorts,
        Self::LinkedIn,
        Self::YouTube,
    ];

    pub const fn preset(self) -> &'static Preset {
        match self {
            Self::TikTok => &TIKTOK,
            Self::InstagramReels => &INSTAGRAM_REELS,
            Self::YouTubeShorts => &YOUTUBE_SHORTS,
            Self::LinkedIn => &LINKEDIN,
            Self::YouTube => &YOUTUBE,
        }
    }

    pub fn length_notice(self, duration_ticks: i64, language: LanguageDto) -> Option<&'static str> {
        let exceeded = self
            .preset()
            .lengths
            .iter()
            .rfind(|notice| duration_ticks > notice.over_seconds * TICKS_PER_SECOND)?;
        Some(match language {
            LanguageDto::Spanish => exceeded.spanish,
            LanguageDto::English => exceeded.english,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_noticed_only_when_it_passes_a_limit_and_the_largest_wins() {
        let notice = |platform: PlatformDto, seconds: i64| {
            let duration = seconds * TICKS_PER_SECOND;
            platform.length_notice(duration, LanguageDto::Spanish)
        };
        assert_eq!(notice(PlatformDto::InstagramReels, 180), None);
        let hidden = notice(PlatformDto::InstagramReels, 181).unwrap();
        assert!(hidden.contains("3 minutos"));
        let refused = notice(PlatformDto::InstagramReels, 1201).unwrap();
        assert!(refused.contains("20 minutos"));
        assert!(notice(PlatformDto::YouTubeShorts, 181).is_some());
        assert_eq!(notice(PlatformDto::YouTube, 900), None);
        assert!(notice(PlatformDto::TikTok, 3601).is_some());
        assert!(notice(PlatformDto::LinkedIn, 901).unwrap().contains("15"));
    }

    #[test]
    fn length_limits_grow_and_names_are_different() {
        for platform in PlatformDto::ALL {
            let preset = platform.preset();
            assert!(!preset.lengths.is_empty());
            assert!(
                preset
                    .lengths
                    .is_sorted_by_key(|notice| notice.over_seconds)
            );
            let same = PlatformDto::ALL
                .iter()
                .filter(|other| other.preset().slug == preset.slug);
            assert_eq!(same.count(), 1);
        }
    }
}
