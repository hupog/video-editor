use crate::error::Result;
use crate::model::TimelineDto;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleFormatDto {
    #[default]
    Srt,
    Vtt,
}

impl SubtitleFormatDto {
    pub const ALL: [Self; 2] = [Self::Srt, Self::Vtt];

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Vtt => "vtt",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleOutputDto {
    #[default]
    InVideo,
    Apart(SubtitleFormatDto),
    Both(SubtitleFormatDto),
}

impl SubtitleOutputDto {
    pub const fn file(self) -> Option<SubtitleFormatDto> {
        match self {
            Self::InVideo => None,
            Self::Apart(format) | Self::Both(format) => Some(format),
        }
    }

    pub const fn is_in_video(self) -> bool {
        !matches!(self, Self::Apart(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedSubtitlesDto {
    pub timeline: Arc<TimelineDto>,
    pub added: usize,
    pub ignored: usize,
}

#[async_trait]
pub trait SubtitleService: Send + Sync {
    async fn import_subtitles(&self, project: Uuid, path: String) -> Result<ImportedSubtitlesDto>;
    async fn export_subtitles(&self, project: Uuid, path: String, replaces: bool)
    -> Result<String>;
}
