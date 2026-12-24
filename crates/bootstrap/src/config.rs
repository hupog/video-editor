use std::path::PathBuf;
use thiserror::Error;

const SPEECH_MODEL: &str = "ggml-large-v3-turbo-q5_0.bin";
const CLAUDE_MODEL: &str = "claude-opus-5-6";
const OLLAMA_MODEL: &str = "gemma4:12b";
const OLLAMA_URL: &str = "http://127.0.0.1:11434";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("no folder for application data was found; set VIDEO_EDITOR_DATA_DIR")]
    NoDataFolder,
    #[error("VIDEO_EDITOR_SPEECH_MODEL points to a missing file: {0}")]
    MissingSpeechModel(PathBuf),
    #[error("VIDEO_EDITOR_ASSISTANT must be claude, ollama or none, not {0}")]
    UnknownAssistant(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantConfig {
    Disabled,
    Claude { model: String },
    Ollama { url: String, model: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub data_dir: PathBuf,
    pub speech_model: PathBuf,
    pub assistant: AssistantConfig,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::read(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    }

    fn read(variable: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let data_dir = variable("VIDEO_EDITOR_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|path| path.join("video-editor")))
            .ok_or(ConfigError::NoDataFolder)?;
        let speech_model = match variable("VIDEO_EDITOR_SPEECH_MODEL").map(PathBuf::from) {
            Some(path) if !path.is_file() => return Err(ConfigError::MissingSpeechModel(path)),
            Some(path) => path,
            None => data_dir.join("models").join(SPEECH_MODEL),
        };
        let model = |default: &str| {
            variable("VIDEO_EDITOR_ASSISTANT_MODEL").unwrap_or_else(|| default.into())
        };
        let assistant = match variable("VIDEO_EDITOR_ASSISTANT").as_deref() {
            Some("claude") => AssistantConfig::Claude {
                model: model(CLAUDE_MODEL),
            },
            Some("ollama") => AssistantConfig::Ollama {
                url: variable("VIDEO_EDITOR_OLLAMA_URL").unwrap_or_else(|| OLLAMA_URL.into()),
                model: model(OLLAMA_MODEL),
            },
            Some("none") | None => AssistantConfig::Disabled,
            Some(other) => return Err(ConfigError::UnknownAssistant(other.into())),
        };
        Ok(Self {
            data_dir,
            speech_model,
            assistant,
        })
    }

    pub fn database(&self) -> PathBuf {
        self.data_dir.join("projects.sqlite")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(values: &[(&str, &str)]) -> Result<Config, ConfigError> {
        Config::read(|name| {
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn values_are_validated_and_have_defaults() {
        let base = ("VIDEO_EDITOR_DATA_DIR", "data");
        let config = read(&[base, ("VIDEO_EDITOR_ASSISTANT", "ollama")]).unwrap();
        assert_eq!(
            config.assistant,
            AssistantConfig::Ollama {
                url: OLLAMA_URL.into(),
                model: OLLAMA_MODEL.into()
            }
        );
        assert_eq!(read(&[base]).unwrap().assistant, AssistantConfig::Disabled);
        assert_eq!(
            read(&[base, ("VIDEO_EDITOR_ASSISTANT", "other")]),
            Err(ConfigError::UnknownAssistant("other".into()))
        );
        assert_eq!(
            read(&[base, ("VIDEO_EDITOR_SPEECH_MODEL", "missing.bin")]),
            Err(ConfigError::MissingSpeechModel("missing.bin".into()))
        );
    }
}
