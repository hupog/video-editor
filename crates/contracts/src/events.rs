use crate::model::{JobId, JobState};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IntegrationEvent {
    JobFinished { job: JobId, state: JobState },
    TimelineChanged { project_id: Uuid, revision: u64 },
    AssetAnalyzed { asset_id: Uuid },
    Resync,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub version: u32,
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub event: IntegrationEvent,
}
