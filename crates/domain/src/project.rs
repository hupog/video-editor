use crate::history::{Delta, Origin, Revision};
use crate::ids::{ProjectId, VersionId};
use crate::time::{TimeCode, TimeRange};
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
    pub content_types: Vec<String>,
    pub audiences: Vec<String>,
    pub goals: Vec<String>,
    pub contexts: Vec<String>,
    pub tones: Vec<String>,
    pub notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    Local,
    ClaudePlan,
    ChatGptPlan,
    ClaudeKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    pub connection: Connection,
    pub model: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiChoices {
    pub drafts: Option<ModelChoice>,
    pub changes: Option<ModelChoice>,
    #[serde(default)]
    pub posts: Option<ModelChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    pub text: String,
    pub duration: TimeRange,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceScript {
    pub script: String,
    #[serde(default)]
    pub directions: String,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub id: VersionId,
    pub name: String,
    pub saved_ms: u64,
    pub duration: TimeCode,
    pub clips: usize,
}
