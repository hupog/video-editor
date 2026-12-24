mod config;

pub use application::Core;
pub use config::{AssistantConfig, Config, ConfigError};

use ai_providers::{Claude, Ollama};
use application::Ports;
use domain::{AiError, AiProvider, StorageError};
use media_io::Probe;
use pipeline::{GpuExporter, LocalAnalyzer};
use std::sync::Arc;
use storage::SqliteRepository;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StartError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("the data folder could not be created")]
    DataFolder(#[from] std::io::Error),
    #[error("the project database could not be opened")]
    Storage(#[from] StorageError),
    #[error("the assistant could not be configured")]
    Assistant(#[from] AiError),
}

pub fn start(config: &Config) -> Result<Core, StartError> {
    std::fs::create_dir_all(&config.data_dir)?;
    let storage = Arc::new(SqliteRepository::open(&config.database())?);
    let assistant: Option<Arc<dyn AiProvider>> = match &config.assistant {
        AssistantConfig::Disabled => None,
        AssistantConfig::Claude { model } => Some(Arc::new(Claude::from_env(model.clone())?)),
        AssistantConfig::Ollama { url, model } => Some(Arc::new(Ollama::new(url, model.clone())?)),
    };
    Ok(Core::new(Ports {
        projects: storage.clone(),
        settings: storage,
        probe: Arc::new(Probe),
        analyzer: Arc::new(LocalAnalyzer::new(config.speech_model.clone())),
        exporter: Arc::new(GpuExporter),
        assistant,
    }))
}
