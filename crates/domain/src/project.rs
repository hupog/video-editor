use crate::history::{Delta, Origin, Revision};
use crate::ids::ProjectId;
use crate::time::TimeRange;
use crate::timeline::Timeline;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorialProfile {
    pub role: String,
    pub purposes: Vec<String>,
    pub audience: String,
    pub tone: String,
    pub language: String,
    pub caption_style: String,
    pub pace: String,
    pub calls_to_action: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    pub text: String,
    pub duration: TimeRange,
}

#[derive(Clone, Debug)]
pub struct StoredProject {
    pub project: Project,
    pub timeline: Timeline,
    pub revision: Revision,
    pub steps: Vec<(Delta, Delta)>,
    pub cursor: usize,
}

#[derive(Clone, Debug)]
pub enum HistoryChange {
    Applied {
        forward: Box<Delta>,
        backward: Box<Delta>,
        origin: Origin,
    },
    CursorMoved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftRecord {
    pub brief: Brief,
    pub model: String,
    pub revision: Revision,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub latency_ms: u64,
}
