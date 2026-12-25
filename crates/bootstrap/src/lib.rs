mod config;

pub use application::Core;
pub use config::{Config, ConfigError};

use ai_providers::Connections;
use application::Ports;
use domain::{PlaybackEngine, StorageError};
use media_io::Probe;
use pipeline::{GpuExporter, LocalAnalyzer, Player, Preview};
use std::sync::Arc;
use storage::SqliteRepository;
use thiserror::Error;
use video_surface::VideoSurface;

#[derive(Debug, Error)]
pub enum StartError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("the data folder could not be created")]
    DataFolder(#[from] std::io::Error),
    #[error("the project database could not be opened")]
    Storage(#[from] StorageError),
}

pub fn start(config: &Config) -> Result<Core, StartError> {
    build(config, None)
}

pub fn start_with_player(config: &Config) -> Result<(Core, Arc<dyn VideoSurface>), StartError> {
    let player = Arc::new(Player::default());
    let core = build(config, Some(player.clone()))?;
    Ok((core, player))
}

fn build(config: &Config, player: Option<Arc<dyn PlaybackEngine>>) -> Result<Core, StartError> {
    std::fs::create_dir_all(&config.data_dir)?;
    let storage = Arc::new(SqliteRepository::open(&config.database())?);
    Ok(Core::new(Ports {
        projects: storage.clone(),
        settings: storage,
        probe: Arc::new(Probe),
        analyzer: Arc::new(LocalAnalyzer::new(config.speech_model.clone())),
        exporter: Arc::new(GpuExporter),
        ai: Arc::new(Connections::new(
            config.ollama_url.clone(),
            config.assistant.clone(),
        )),
        preview: Arc::new(Preview),
        player,
    }))
}
