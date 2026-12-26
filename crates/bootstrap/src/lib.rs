mod config;

pub use application::Core;
pub use config::{Config, NoSettingsFolder, Setup};

use ai_providers::Connections;
use application::Ports;
use domain::{PlaybackEngine, StorageError};
use media_io::Probe;
use pipeline::{
    GpuExporter, KitFontReader, LocalAnalyzer, LocalDictation, LocalFaces, LocalSounds, Player,
    Preview,
};
use std::path::PathBuf;
use std::sync::Arc;
use storage::SqliteRepository;
use thiserror::Error;
use video_surface::VideoSurface;
use web_media::Library;

const WEB_AGENT: &str = concat!("video-editor/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Error)]
pub enum StartError {
    #[error("the data folder could not be created")]
    DataFolder(#[from] std::io::Error),
    #[error("the project database could not be opened")]
    Storage(#[from] StorageError),
}

pub fn start(config: &Config) -> Result<Core, StartError> {
    build(config, None)
}

pub fn start_with_player(config: &Config) -> Result<(Core, Arc<dyn VideoSurface>), StartError> {
    let player = Arc::new(Player::new(brand_folder(config)));
    let core = build(config, Some(player.clone()))?;
    Ok((core, player))
}

fn brand_folder(config: &Config) -> PathBuf {
    config.data_dir.join("brand")
}

fn build(config: &Config, player: Option<Arc<dyn PlaybackEngine>>) -> Result<Core, StartError> {
    std::fs::create_dir_all(&config.data_dir)?;
    let storage = Arc::new(SqliteRepository::open(&config.database())?);
    let analyzer = Arc::new(LocalAnalyzer::new(config.speech_model.clone()));
    Ok(Core::new(Ports {
        projects: storage.clone(),
        settings: storage.clone(),
        examples: storage,
        probe: Arc::new(Probe),
        analyzer: analyzer.clone(),
        dictation: Arc::new(LocalDictation::new(analyzer)),
        exporter: Arc::new(GpuExporter::new(brand_folder(config))),
        ai: Arc::new(Connections::new(config.ollama_url.clone())),
        preview: Arc::new(Preview),
        faces: Arc::new(LocalFaces::default()),
        sounds: Arc::new(LocalSounds),
        player,
        light_copies: config.data_dir.join("light-copies"),
        web: Arc::new(Library::new(WEB_AGENT)),
        web_folder: config.data_dir.join("web-media"),
        fonts: Arc::new(KitFontReader),
        brand_folder: brand_folder(config),
    }))
}
