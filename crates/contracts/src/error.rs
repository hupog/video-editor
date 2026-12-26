use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, ServiceError>;

#[derive(Clone, Debug, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServiceError {
    #[error("{entity} was not found")]
    NotFound { entity: String },
    #[error("invalid request: {reason}")]
    Invalid { reason: String },
    #[error("the project changed; current revision is {current_revision}")]
    Conflict { current_revision: u64 },
    #[error("cancelled")]
    Cancelled,
    #[error("{service} is unavailable")]
    Unavailable {
        service: String,
        retry_after_ms: Option<u64>,
    },
    #[error("no assistant is chosen for this task")]
    AssistantOff,
    #[error("the operation took too long")]
    Timeout,
    #[error("version {found} is not supported, expected {expected}")]
    VersionMismatch { expected: u32, found: u32 },
    #[error("sending data to a cloud provider needs the user's consent")]
    ConsentRequired,
    #[error("the provider rejected the credentials")]
    Unauthorized,
    #[error("the assistant could not produce a valid edit: {reason}")]
    AssistantFailed { reason: String },
    #[error("internal error, see the log entry {diagnostic_id}")]
    Internal { diagnostic_id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SetupError {
    #[error("the folder cannot be used")]
    DataFolder,
    #[error("the speech model file does not exist")]
    SpeechModel,
    #[error("the Ollama address is not valid")]
    OllamaUrl,
    #[error("the space for light copies is not valid")]
    LightCopies,
    #[error("the settings could not be saved")]
    NotSaved,
    #[error("the application could not restart")]
    NotRestarted,
}
