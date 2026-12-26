use crate::error::Result;
use crate::model::{
    ClipDto, ClipKind, Curve, JobId, ProjectSummary, TimelineCommandDto, TimelineDto,
};
use crate::steady::SteadyDto;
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
    pub path: Vec<(i64, i64)>,
    pub group: Option<Uuid>,
    pub name: Option<String>,
    pub tint: Option<TintDto>,
    pub steady: Option<SteadyDto>,
}

impl ClipDetailsDto {
    pub fn is_steady(&self) -> bool {
        !self.backward && !self.still && self.ramp.is_empty()
    }
}

impl ClipDto {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "a moment of the timeline stays far below the f64 integer limit"
    )]
    pub fn source_at(&self, elapsed_ticks: i64) -> Option<i64> {
        let (ClipKind::Asset {
            source_start_ticks, ..
        }
        | ClipKind::Nested {
            source_start_ticks, ..
        }) = self.kind
        else {
            return None;
        };
        let path = &self.details.path;
        let next = path
            .partition_point(|(at, _)| *at <= elapsed_ticks)
            .clamp(1, path.len().max(2) - 1);
        let (Some(from), Some(to)) = (path.get(next - 1), path.get(next)) else {
            let played = elapsed_ticks as f64 * f64::from(self.speed_percent) / 100.0;
            return Some(source_start_ticks + played as i64);
        };
        let part = (elapsed_ticks - from.0) as f64 / (to.0 - from.0).max(1) as f64;
        Some(from.1 + ((to.1 - from.1) as f64 * part) as i64)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "a moment of the timeline stays far below the f64 integer limit"
    )]
    pub fn elapsed_at(&self, source_ticks: i64) -> Option<i64> {
        self.details.path.windows(2).find_map(|part| {
            let (from, to) = (part[0], part[1]);
            let (low, high) = (from.1.min(to.1), from.1.max(to.1));
            let is_here = low < high && (low..=high).contains(&source_ticks);
            is_here.then(|| {
                let part = (source_ticks - from.1) as f64 / (to.1 - from.1) as f64;
                from.0 + ((to.0 - from.0) as f64 * part) as i64
            })
        })
    }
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
    Effects,
    Design,
    Steady,
}

impl AttributeGroup {
    pub const ALL: [Self; 9] = [
        Self::Picture,
        Self::Color,
        Self::Mask,
        Self::Sound,
        Self::Speed,
        Self::Transition,
        Self::Effects,
        Self::Design,
        Self::Steady,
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
    Mark {
        at_ticks: i64,
        label: String,
        note: String,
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
