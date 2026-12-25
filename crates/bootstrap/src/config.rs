use ai_providers::Ollama;
use contracts::{LanguageDto, SetupDto, SetupError, SetupService};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use thiserror::Error;

const FOLDER: &str = "video-editor";
const SETTINGS_FILE: &str = "settings.json";
const OLLAMA_URL: &str = "http://127.0.0.1:11434";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("this system has no folder for application settings; set VIDEO_EDITOR_CONFIG_DIR")]
pub struct NoSettingsFolder;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub data_dir: PathBuf,
    pub speech_model: Option<PathBuf>,
    pub ollama_url: String,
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
    }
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

    pub fn is_ready(&self) -> bool {
        self.saved && is_writable(Path::new(&self.current().data_folder))
    }

    pub fn config(&self) -> Config {
        let current = self.current();
        Config {
            data_dir: current.data_folder.into(),
            speech_model: current.speech_model.map(PathBuf::from),
            ollama_url: current.ollama_url,
        }
    }
}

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
        std::env::current_exe()
            .and_then(|program| Command::new(program).spawn())
            .map(drop)
            .map_err(|error| {
                tracing::error!(%error, "the application could not restart");
                SetupError::NotRestarted
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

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
            ..valid
        };
        assert_eq!(setup.save(relative), Err(SetupError::DataFolder));
        assert_eq!(setup.save(no_model), Err(SetupError::SpeechModel));
        assert_eq!(setup.save(no_address), Err(SetupError::OllamaUrl));
        assert!(!Setup::at(folder.path(), |_| None).is_ready());
    }
}
