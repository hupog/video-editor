use crate::error::Result;
use crate::model::TimelineDto;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BeatsDto {
    pub tempo: Option<f64>,
    pub at_ticks: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausesDto {
    pub fillers: bool,
    pub silences: bool,
}

impl Default for PausesDto {
    fn default() -> Self {
        Self {
            fillers: true,
            silences: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseCutDto {
    pub at_ticks: i64,
    pub duration_ticks: i64,
    pub fillers: Vec<String>,
    pub silence: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundPausesDto {
    pub revision: u64,
    pub cuts: Vec<PauseCutDto>,
}

impl FoundPausesDto {
    pub fn fillers(&self) -> usize {
        self.cuts.iter().map(|cut| cut.fillers.len()).sum()
    }

    pub fn silences(&self) -> usize {
        self.cuts.iter().filter(|cut| cut.silence).count()
    }

    pub fn duration_ticks(&self) -> i64 {
        self.cuts.iter().map(|cut| cut.duration_ticks).sum()
    }
}

#[async_trait]
pub trait RhythmService: Send + Sync {
    async fn beats(&self, project: Uuid, asset: Uuid) -> Result<BeatsDto>;
    async fn cut_on_beat(&self, project: Uuid, clips: Vec<Uuid>) -> Result<Arc<TimelineDto>>;
    async fn find_pauses(
        &self,
        project: Uuid,
        clips: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Result<FoundPausesDto>;
    async fn remove_pauses(
        &self,
        project: Uuid,
        expected_revision: u64,
        clips: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Result<Arc<TimelineDto>>;
}
