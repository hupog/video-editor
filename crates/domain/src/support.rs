use crate::ports::{AiError, StorageError};
use crate::project::Connection;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::SystemTime;

pub const UNFINISHED_PREFIX: &str = ".video-editor-";
pub const UNFINISHED_SUFFIX: &str = ".partial";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpaceUse {
    pub light_copies: u64,
    pub web_media: u64,
    pub speech_models: u64,
    pub projects: u64,
    pub logs: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFile {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub used_at: SystemTime,
}

pub trait OwnFiles: Send + Sync {
    fn space(&self) -> SpaceUse;
    fn light_copies(&self) -> Vec<StoredFile>;
    fn web_media(&self) -> Vec<StoredFile>;
    fn mark_light_copy_used(&self, name: &str);
    fn remove_light_copy(&self, name: &str) -> bool;
    fn remove_web_media(&self, name: &str) -> bool;
    fn when_alone(&self, work: &mut dyn FnMut()) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiPurpose {
    Draft,
    Change,
    Script,
    Test,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiOutcome {
    Answered,
    Interrupted,
    Unauthorized,
    UnknownModel,
    Unavailable,
    Timeout,
    Refused,
    Unreadable,
}

impl From<&AiError> for AiOutcome {
    fn from(error: &AiError) -> Self {
        match error {
            AiError::Unauthorized => Self::Unauthorized,
            AiError::UnknownModel => Self::UnknownModel,
            AiError::RateLimited { .. } | AiError::Unavailable => Self::Unavailable,
            AiError::Timeout => Self::Timeout,
            AiError::Refused => Self::Refused,
            AiError::Incomplete(_) | AiError::Protocol(_) => Self::Unreadable,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCall {
    pub at_ms: u64,
    pub purpose: AiPurpose,
    pub connection: Connection,
    pub model: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub duration_ms: u64,
    pub outcome: AiOutcome,
}

pub trait AiCallLog: Send + Sync {
    fn record_call(&self, call: &AiCall) -> Result<(), StorageError>;
    fn calls(&self) -> Result<Vec<AiCall>, StorageError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graphics {
    pub name: String,
    pub driver: String,
    pub backend: String,
    pub is_software: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsFacts {
    pub is_spanish: bool,
    pub has_speech_model: bool,
    pub is_ollama_local: bool,
    pub announces_versions: bool,
    pub custom_shortcuts: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub at: String,
    pub level: String,
    pub origin: String,
    pub message: String,
    pub place: String,
}

pub trait Machine: Send + Sync {
    fn version(&self) -> String;
    fn system(&self) -> String;
    fn media_library(&self) -> String;
    fn graphics(&self) -> Option<Graphics>;
    fn settings(&self) -> SettingsFacts;
    fn recent_log(&self) -> Vec<LogLine>;
}
