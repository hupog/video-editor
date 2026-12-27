mod config;
mod logs;
mod machine;

pub use application::Core;
pub use config::{Config, NoSettingsFolder, Setup};
pub use logs::{LogSource, record};

use ai_providers::Connections;
use application::Ports;
use domain::{PlaybackEngine, StorageError};
use machine::LocalMachine;
use media_io::Probe;
use pipeline::{
    GpuExporter, KitFontReader, LocalAnalyzer, LocalCamera, LocalDictation, LocalFaces,
    LocalSounds, Player, Preview,
};
use std::path::PathBuf;
use std::sync::Arc;
use storage::{DataFolder, SqliteRepository};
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

impl StartError {
    pub const fn explained(&self) -> [&'static str; 2] {
        match self {
            Self::DataFolder(_) => [
                "No se puede usar la carpeta de los proyectos. Si está en un disco externo, conéctalo y vuelve a abrir la aplicación; si no, elige otra carpeta a continuación.",
                "The folder of the projects cannot be used. If it is on an external drive, connect it and open the application again; otherwise, choose another folder next.",
            ],
            Self::Storage(StorageError::UnsupportedVersion(_)) => [
                "Estos proyectos se guardaron con una versión más nueva de la aplicación. Instala la última versión para abrirlos. No se ha cambiado nada.",
                "These projects were saved with a newer version of the application. Install the latest version to open them. Nothing was changed.",
            ],
            Self::Storage(StorageError::DiskFull) => [
                "No queda espacio en el disco de los proyectos. Libera espacio y vuelve a abrir la aplicación. No se ha perdido nada.",
                "The disk of the projects is full. Free some space and open the application again. Nothing was lost.",
            ],
            Self::Storage(_) => [
                "No se puede abrir el archivo de los proyectos (projects.sqlite): está dañado o lo usa otro programa. Cierra las demás ventanas y prueba otra vez. Antes de borrar nada, haz una copia de esa carpeta.",
                "The file of the projects (projects.sqlite) cannot be opened: it is damaged or another program is using it. Close the other windows and try again. Before you delete anything, make a copy of that folder.",
            ],
        }
    }
}

pub fn start(config: &Config) -> Result<Core, StartError> {
    build(config, None)
}

pub fn note_failed_start(error: &StartError) {
    let cause = std::error::Error::source(error).map(ToString::to_string);
    tracing::error!(%error, cause, "the application could not start");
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
    let files = Arc::new(DataFolder::open(&config.data_dir));
    let analyzer = Arc::new(LocalAnalyzer::new(config.speech_model.clone()));
    let core = Core::new(Ports {
        projects: storage.clone(),
        settings: storage.clone(),
        examples: storage.clone(),
        calls: storage,
        probe: Arc::new(Probe),
        analyzer: analyzer.clone(),
        dictation: Arc::new(LocalDictation::new(analyzer)),
        exporter: Arc::new(GpuExporter::new(brand_folder(config))),
        ai: Arc::new(Connections::new(config.ollama_url.clone())),
        preview: Arc::new(Preview::default()),
        faces: Arc::new(LocalFaces::default()),
        sounds: Arc::new(LocalSounds),
        camera: Arc::new(LocalCamera),
        player,
        light_copies: files.light_copies_folder(),
        web: Arc::new(Library::new(WEB_AGENT)),
        web_folder: files.web_folder(),
        files,
        fonts: Arc::new(KitFontReader),
        brand_folder: brand_folder(config),
        light_copies_limit: config.light_copies_limit,
        machine: Arc::new(LocalMachine {
            data_dir: config.data_dir.clone(),
            settings: config.facts,
        }),
    });
    core.tidy();
    Ok(core)
}
