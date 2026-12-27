use crate::machine::is_this_computer;
use ai_providers::Ollama;
use contracts::{
    BoxStream, DownloadDto, LanguageDto, SetupDto, SetupError, SetupService, ThemeDto,
};
use domain::SettingsFacts;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use thiserror::Error;
use tokio::sync::mpsc::unbounded_channel;
use tokio_stream::wrappers::UnboundedReceiverStream;
use web_media::{RemoteFile, download, latest_version};

const FOLDER: &str = "video-editor";
const SETTINGS_FILE: &str = "settings.json";
const MODELS_FOLDER: &str = "models";
const SPEECH_MODEL: RemoteFile<'static> = RemoteFile {
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
    name: "ggml-large-v3-turbo-q5_0.bin",
    bytes: 574_041_195,
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
};
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BROWSER: &str = if cfg!(windows) {
    "explorer"
} else if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};
const GIGABYTE: u64 = 1_000_000_000;
const OLLAMA_URL: &str = "http://127.0.0.1:11434";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("this system has no folder for application settings; set VIDEO_EDITOR_CONFIG_DIR")]
pub struct NoSettingsFolder;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub data_dir: PathBuf,
    pub speech_model: Option<PathBuf>,
    pub ollama_url: String,
    pub light_copies_limit: u64,
    pub facts: SettingsFacts,
}

impl Config {
    pub fn database(&self) -> PathBuf {
        self.data_dir.join("projects.sqlite")
    }
}

pub struct Setup {
    file: PathBuf,
    current: Mutex<SetupDto>,
    saved: bool,
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn system_language() -> LanguageDto {
    match sys_locale::get_locale() {
        Some(locale) if locale.starts_with("es") => LanguageDto::Spanish,
        _ => LanguageDto::English,
    }
}

fn suggested(variable: impl Fn(&str) -> Option<String>) -> SetupDto {
    let folder = || {
        let base = dirs::data_local_dir()?;
        Some(base.join(FOLDER).to_string_lossy().into_owned())
    };
    SetupDto {
        language: system_language(),
        data_folder: variable("VIDEO_EDITOR_DATA_DIR")
            .or_else(folder)
            .unwrap_or_default(),
        speech_model: variable("VIDEO_EDITOR_SPEECH_MODEL"),
        ollama_url: variable("VIDEO_EDITOR_OLLAMA_URL").unwrap_or_else(|| OLLAMA_URL.into()),
        panels: Vec::new(),
        theme: ThemeDto::Dark,
        shortcuts: BTreeMap::new(),
        announce_versions: true,
        light_copies_gb: SetupDto::USUAL_LIGHT_COPIES_GB,
    }
}

fn is_newer(found: &str, current: &str) -> bool {
    let numbers = |version: &str| -> Option<Vec<u32>> {
        version.split('.').map(|part| part.parse().ok()).collect()
    };
    numbers(found).is_some_and(|found| Some(found) > numbers(current))
}

fn is_writable(folder: &Path) -> bool {
    folder.is_absolute()
        && std::fs::create_dir_all(folder).is_ok()
        && tempfile::tempfile_in(folder).is_ok()
}

impl Setup {
    pub fn load() -> Result<Self, NoSettingsFolder> {
        let folder = variable("VIDEO_EDITOR_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::config_dir().map(|path| path.join(FOLDER)))
            .ok_or(NoSettingsFolder)?;
        Ok(Self::at(&folder, variable))
    }

    fn at(folder: &Path, variable: impl Fn(&str) -> Option<String>) -> Self {
        let file = folder.join(SETTINGS_FILE);
        let saved = std::fs::read(&file)
            .ok()
            .and_then(|content| serde_json::from_slice(&content).ok());
        Self {
            file,
            saved: saved.is_some(),
            current: Mutex::new(saved.unwrap_or_else(|| suggested(variable))),
        }
    }

    pub fn start_again(&self, arguments: &[&str]) -> Result<(), SetupError> {
        std::env::current_exe()
            .and_then(|program| Command::new(program).args(arguments).spawn())
            .map(drop)
            .map_err(|error| {
                tracing::error!(%error, "the application could not restart");
                SetupError::NotRestarted
            })
    }

    pub fn is_ready(&self) -> bool {
        self.saved && is_writable(Path::new(&self.current().data_folder))
    }

    pub fn config(&self) -> Config {
        let current = self.current();
        let facts = SettingsFacts {
            has_speech_model: current
                .speech_model
                .as_ref()
                .is_some_and(|model| Path::new(model).is_file()),
            is_ollama_local: is_this_computer(&current.ollama_url),
            announces_versions: current.announce_versions,
            custom_shortcuts: current.shortcuts.len(),
        };
        Config {
            facts,
            light_copies_limit: u64::from(current.light_copies_gb) * GIGABYTE,
            data_dir: current.data_folder.into(),
            speech_model: current.speech_model.map(PathBuf::from),
            ollama_url: current.ollama_url,
        }
    }
}

#[async_trait::async_trait]
impl SetupService for Setup {
    fn current(&self) -> SetupDto {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn save(&self, setup: SetupDto) -> Result<(), SetupError> {
        if !is_writable(Path::new(&setup.data_folder)) {
            return Err(SetupError::DataFolder);
        }
        if let Some(model) = &setup.speech_model
            && !Path::new(model).is_file()
        {
            return Err(SetupError::SpeechModel);
        }
        if !setup.ollama_url.starts_with("http")
            || Ollama::new(&setup.ollama_url, String::new()).is_err()
        {
            return Err(SetupError::OllamaUrl);
        }
        if !(1..=SetupDto::MOST_LIGHT_COPIES_GB).contains(&setup.light_copies_gb) {
            return Err(SetupError::LightCopies);
        }
        let folder = self.file.parent().ok_or(SetupError::NotSaved)?;
        let written = std::fs::create_dir_all(folder).and_then(|()| {
            let mut file = tempfile::NamedTempFile::new_in(folder)?;
            serde_json::to_writer_pretty(&mut file, &setup)?;
            file.persist(&self.file)?;
            Ok(())
        });
        if let Err(error) = written {
            tracing::error!(%error, "the settings could not be saved");
            return Err(SetupError::NotSaved);
        }
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = setup;
        Ok(())
    }

    fn restart(&self) -> Result<(), SetupError> {
        self.start_again(&[])
    }

    fn speech_model_bytes(&self) -> u64 {
        SPEECH_MODEL.bytes
    }

    fn download_speech_model(&self, data_folder: String) -> BoxStream<DownloadDto> {
        let (sender, receiver) = unbounded_channel();
        std::thread::spawn(move || {
            let step = SPEECH_MODEL.bytes / 200;
            let told = Cell::new(0);
            let folder = Path::new(&data_folder);
            let result = if is_writable(folder) {
                download(&SPEECH_MODEL, &folder.join(MODELS_FOLDER), |done_bytes| {
                    if done_bytes < told.get() + step {
                        return !sender.is_closed();
                    }
                    told.set(done_bytes);
                    sender.send(DownloadDto::Running { done_bytes }).is_ok()
                })
                .inspect_err(|error| tracing::warn!(%error, "the speech model is missing"))
                .ok()
            } else {
                None
            };
            let last = result.map_or(DownloadDto::Failed, |path| DownloadDto::Ready {
                path: path.to_string_lossy().into_owned(),
            });
            if sender.send(last).is_err() {
                tracing::debug!("the download was cancelled");
            }
        });
        Box::pin(UnboundedReceiverStream::new(receiver))
    }

    async fn newer_version(&self) -> Option<String> {
        latest_version(REPOSITORY)
            .await
            .inspect_err(|error| tracing::warn!(%error, "new versions could not be checked"))
            .ok()
            .flatten()
            .filter(|found| is_newer(found, VERSION))
    }

    fn show_newer_version(&self) {
        let page = format!("{REPOSITORY}/releases/latest");
        if let Err(error) = Command::new(BROWSER).arg(page).spawn() {
            tracing::error!(%error, "the download page could not be opened");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use tokio_stream::StreamExt;

    #[test]
    fn the_first_run_suggests_values_and_later_runs_use_the_saved_ones() {
        let folder = TempDir::new().unwrap();
        let data = folder.path().join("data").to_string_lossy().into_owned();
        let environment =
            |name: &str| (name == "VIDEO_EDITOR_DATA_DIR").then(|| "from-variable".into());
        let first = Setup::at(folder.path(), environment);
        assert!(!first.is_ready());
        assert_eq!(first.current().data_folder, "from-variable");
        let chosen = SetupDto {
            data_folder: data,
            ..first.current()
        };
        first.save(chosen.clone()).unwrap();
        let second = Setup::at(folder.path(), environment);
        assert!(second.is_ready());
        assert_eq!(second.current(), chosen);
    }

    #[test]
    fn only_later_versions_are_announced() {
        assert!(is_newer("0.10.0", "0.9.3"));
        assert!(is_newer("1.0.0", "0.9.3"));
        assert!(!is_newer("0.9.3", "0.9.3"));
        assert!(!is_newer("0.9.2", "0.9.3"));
        assert!(!is_newer("next", "0.9.3"));
    }

    #[test]
    fn settings_of_an_earlier_version_are_kept() {
        let folder = TempDir::new().unwrap();
        let content = r#"{"language":"spanish","data_folder":"/mine","speech_model":null,"ollama_url":"http://x"}"#;
        std::fs::write(folder.path().join(SETTINGS_FILE), content).unwrap();
        let current = Setup::at(folder.path(), |_| None).current();
        assert_eq!(current.data_folder, "/mine");
        assert_eq!(current.theme, ThemeDto::Dark);
        assert!(current.announce_versions);
        assert_eq!(current.light_copies_gb, 20);
    }

    #[test]
    fn unusable_values_are_refused_and_nothing_is_saved() {
        let folder = TempDir::new().unwrap();
        let setup = Setup::at(folder.path(), |_| None);
        let valid = SetupDto {
            data_folder: folder.path().to_string_lossy().into_owned(),
            ..setup.current()
        };
        let relative = SetupDto {
            data_folder: "relative".into(),
            ..valid.clone()
        };
        let no_model = SetupDto {
            speech_model: Some("missing.bin".into()),
            ..valid.clone()
        };
        let no_address = SetupDto {
            ollama_url: "nothing".into(),
            ..valid.clone()
        };
        let no_space = SetupDto {
            light_copies_gb: 0,
            ..valid
        };
        assert_eq!(setup.save(no_space), Err(SetupError::LightCopies));
        assert_eq!(setup.save(relative), Err(SetupError::DataFolder));
        assert_eq!(setup.save(no_model), Err(SetupError::SpeechModel));
        assert_eq!(setup.save(no_address), Err(SetupError::OllamaUrl));
        assert!(!Setup::at(folder.path(), |_| None).is_ready());
    }

    #[tokio::test]
    #[ignore = "downloads 574 MB; run it with --release --ignored --nocapture"]
    async fn the_suggested_speech_model_downloads_completely() {
        let folder = TempDir::new().unwrap();
        let setup = Setup::at(folder.path(), |_| None);
        let data = folder.path().to_string_lossy().into_owned();
        let mut steps = setup.download_speech_model(data);
        let mut count = 0;
        while let Some(step) = steps.next().await {
            count += 1;
            match step {
                DownloadDto::Running { done_bytes } => assert!(done_bytes <= SPEECH_MODEL.bytes),
                DownloadDto::Ready { path } => {
                    let size = Path::new(&path).metadata().unwrap().len();
                    assert_eq!(size, SPEECH_MODEL.bytes);
                }
                DownloadDto::Failed => panic!("the download failed"),
            }
        }
        println!("{count} steps");
        assert!(count > 100);
    }
}
