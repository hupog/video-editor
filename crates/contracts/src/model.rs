use crate::error::ServiceError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const TICKS_PER_SECOND: i64 = 705_600_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetDto {
    pub id: Uuid,
    pub path: String,
    pub duration_ticks: Option<i64>,
    pub width: u32,
    pub height: u32,
    pub has_video: bool,
    pub has_audio: bool,
    pub analyzed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentDto {
    pub start_ticks: i64,
    pub end_ticks: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisDto {
    pub language: String,
    pub segments: Vec<SegmentDto>,
    pub silences: usize,
    pub scene_cuts: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefDto {
    pub text: String,
    pub min_seconds: u32,
    pub max_seconds: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorialProfileDto {
    pub role: String,
    pub purposes: Vec<String>,
    pub audience: String,
    pub tone: String,
    pub language: String,
    pub caption_style: String,
    pub pace: String,
    pub calls_to_action: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackType {
    Video,
    Audio,
    Caption,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClipKind {
    Asset {
        asset_id: Uuid,
        source_start_ticks: i64,
    },
    Title {
        text: String,
    },
    Caption {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipDto {
    pub id: Uuid,
    pub start_ticks: i64,
    pub duration_ticks: i64,
    pub kind: ClipKind,
    pub link_id: Option<Uuid>,
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackDto {
    pub id: Uuid,
    pub kind: TrackType,
    pub name: String,
    pub locked: bool,
    pub clips: Vec<ClipDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineDto {
    pub project_id: Uuid,
    pub revision: u64,
    pub width: u32,
    pub height: u32,
    pub duration_ticks: i64,
    pub tracks: Vec<TrackDto>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipEdge {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimStyle {
    Normal,
    Ripple,
    Roll,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TimelineCommandDto {
    RemoveClips {
        clips: Vec<Uuid>,
        ripple: bool,
    },
    Split {
        clip: Uuid,
        at_ticks: i64,
    },
    Trim {
        clip: Uuid,
        edge: ClipEdge,
        delta_ticks: i64,
        style: TrimStyle,
    },
    Move {
        clips: Vec<Uuid>,
        delta_ticks: i64,
    },
    Slip {
        clip: Uuid,
        delta_ticks: i64,
    },
    Slide {
        clip: Uuid,
        delta_ticks: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobId(pub Uuid);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Import,
    Analysis,
    Draft,
    Refinement,
    Export,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobOutcome {
    AssetsImported { assets: Vec<Uuid> },
    AssetAnalyzed { asset: Uuid },
    TimelineEdited { revision: u64, summary: String },
    Exported { path: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running { progress: f32 },
    Succeeded { outcome: JobOutcome },
    Failed { error: ServiceError },
    Cancelled,
}

impl JobState {
    pub const fn is_final(&self) -> bool {
        matches!(
            self,
            Self::Succeeded { .. } | Self::Failed { .. } | Self::Cancelled
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobStatusDto {
    pub id: JobId,
    pub kind: JobKind,
    pub state: JobState,
}
