use crate::error::Result;
use crate::model::{Curve, JobId, ProjectSummary, TimelineCommandDto, TimelineDto};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TintDto {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl TintDto {
    pub const ALL: [Self; 8] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RatePointDto {
    pub at_ticks: i64,
    pub percent: f32,
    pub curve: Curve,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipDetailsDto {
    pub backward: bool,
    pub still: bool,
    pub keep_pitch: bool,
    pub ramp: Vec<RatePointDto>,
    pub group: Option<Uuid>,
    pub name: Option<String>,
    pub tint: Option<TintDto>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeGroup {
    Picture,
    Color,
    Mask,
    Sound,
    Speed,
    Transition,
}

impl AttributeGroup {
    pub const ALL: [Self; 6] = [
        Self::Picture,
        Self::Color,
        Self::Mask,
        Self::Sound,
        Self::Speed,
        Self::Transition,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum MontageDto {
    PasteAttributes {
        content: String,
        clips: Vec<Uuid>,
        groups: Vec<AttributeGroup>,
    },
    ClearAttributes {
        clips: Vec<Uuid>,
        groups: Vec<AttributeGroup>,
    },
    CloseGaps {
        track: Option<Uuid>,
    },
    ClearRange {
        start_ticks: i64,
        end_ticks: i64,
        close: bool,
    },
    Replace {
        clip: Uuid,
        asset: Uuid,
        source_start_ticks: i64,
    },
    Freeze {
        clip: Uuid,
        at_ticks: i64,
        duration_ticks: i64,
    },
    SetBackward {
        clip: Uuid,
        backward: bool,
    },
    SetRatePoint {
        clip: Uuid,
        point: RatePointDto,
    },
    RemoveRatePoint {
        clip: Uuid,
        at_ticks: i64,
    },
    SetRamp {
        clip: Uuid,
        points: Vec<RatePointDto>,
    },
    FitDuration {
        clip: Uuid,
        duration_ticks: i64,
    },
    KeepPitch {
        clip: Uuid,
        keep: bool,
    },
    Group {
        clips: Vec<Uuid>,
    },
    Ungroup {
        clips: Vec<Uuid>,
    },
    Rename {
        clip: Uuid,
        name: String,
    },
    Tint {
        clips: Vec<Uuid>,
        tint: Option<TintDto>,
    },
    SetMarker {
        marker: Uuid,
        at_ticks: i64,
        label: String,
        note: String,
        tint: Option<TintDto>,
    },
}

impl From<MontageDto> for TimelineCommandDto {
    fn from(edit: MontageDto) -> Self {
        Self::Montage { edit }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitDto {
    Clips(Vec<Uuid>),
    Range { start_ticks: i64, end_ticks: i64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MomentDto {
    pub id: Uuid,
    pub at_ticks: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDto {
    pub id: Uuid,
    pub name: String,
    pub saved_ms: u64,
    pub duration_ticks: i64,
    pub clips: usize,
}

#[async_trait]
pub trait MontageService: Send + Sync {
    async fn split_scenes(&self, project: Uuid, clip: Uuid) -> Result<Arc<TimelineDto>>;
    async fn source_moment(&self, project: Uuid, clip: Uuid, at_ticks: i64) -> Result<MomentDto>;
    async fn moments_of(
        &self,
        project: Uuid,
        asset: Uuid,
        source_ticks: i64,
    ) -> Result<Vec<MomentDto>>;
    async fn refine_within(&self, project: Uuid, request: String, limit: LimitDto)
    -> Result<JobId>;
    async fn versions(&self, project: Uuid) -> Result<Vec<VersionDto>>;
    async fn save_version(&self, project: Uuid, name: String) -> Result<VersionDto>;
    async fn open_version(&self, project: Uuid, version: Uuid) -> Result<Arc<TimelineDto>>;
    async fn forget_version(&self, project: Uuid, version: Uuid) -> Result<()>;
    async fn duplicate(&self, project: Uuid, name: String) -> Result<ProjectSummary>;
}
