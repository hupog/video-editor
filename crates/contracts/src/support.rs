use crate::error::Result;
use crate::model::{AiConnectionDto, LanguageDto};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

impl LanguageDto {
    pub const fn pick(self, spanish: &'static str, english: &'static str) -> &'static str {
        match self {
            Self::Spanish => spanish,
            Self::English => english,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceDto {
    pub light_copies: u64,
    pub light_copies_limit: u64,
    pub web_media: u64,
    pub speech_models: u64,
    pub projects: u64,
    pub logs: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebFileDto {
    pub id: String,
    pub name: String,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CleanupDto {
    Done { freed_bytes: u64, kept: usize },
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiPurposeDto {
    Draft,
    Change,
    Script,
    Post,
    Test,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiOutcomeDto {
    Answered,
    Interrupted,
    Unauthorized,
    UnknownModel,
    Unavailable,
    Timeout,
    Refused,
    Unreadable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCallDto {
    pub at_ms: u64,
    pub purpose: AiPurposeDto,
    pub connection: AiConnectionDto,
    pub model: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub duration_ms: u64,
    pub outcome: AiOutcomeDto,
}

impl AiPurposeDto {
    pub const fn label(self, language: LanguageDto) -> &'static str {
        match self {
            Self::Draft => language.pick("Borrador", "Draft"),
            Self::Change => language.pick("Cambio", "Change"),
            Self::Script => language.pick("Guion", "Script"),
            Self::Post => language.pick("Texto para publicar", "Text to publish"),
            Self::Test => language.pick("Prueba", "Test"),
        }
    }
}

impl AiOutcomeDto {
    pub const fn label(self, language: LanguageDto) -> &'static str {
        match self {
            Self::Answered => language.pick("contestó", "answered"),
            Self::Interrupted => language.pick("interrumpida", "interrupted"),
            Self::Unauthorized => language.pick("sin acceso", "no access"),
            Self::UnknownModel => language.pick("el modelo no existe", "unknown model"),
            Self::Unavailable => language.pick("no disponible", "not available"),
            Self::Timeout => language.pick("tardó demasiado", "took too long"),
            Self::Refused => language.pick("no quiso contestar", "refused"),
            Self::Unreadable => language.pick("respuesta incompleta", "incomplete answer"),
        }
    }
}

impl AiCallDto {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a duration in seconds is shown with one decimal"
    )]
    pub fn line(&self, language: LanguageDto) -> String {
        let seconds = format!("{:.1} s", self.duration_ms as f64 / 1000.0);
        let mut parts = vec![
            self.purpose.label(language).to_owned(),
            format!("{} {}", self.connection.label(language), self.model),
            seconds,
        ];
        if let (Some(input), Some(output)) = (self.input_tokens, self.output_tokens) {
            parts.push(format!("{input} + {output} tokens"));
        }
        parts.push(self.outcome.label(language).to_owned());
        parts.join(" · ")
    }
}

impl AiConnectionDto {
    pub const fn label(self, language: LanguageDto) -> &'static str {
        match self {
            Self::Local => language.pick("en este equipo", "on this computer"),
            Self::ClaudePlan => language.pick("suscripción de Claude", "Claude subscription"),
            Self::ChatGptPlan => language.pick("suscripción de ChatGPT", "ChatGPT subscription"),
            Self::ClaudeKey => language.pick("clave de Claude", "Claude key"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphicsDto {
    pub name: String,
    pub is_software: bool,
}

pub fn size_label(bytes: u64) -> String {
    let tenths = |unit: u64| format!("{}.{}", bytes / unit, bytes % unit * 10 / unit);
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{} MB", tenths(1_000_000)),
        _ => format!("{} GB", tenths(1_000_000_000)),
    }
}

#[async_trait]
pub trait SupportService: Send + Sync {
    async fn space(&self) -> Result<SpaceDto>;
    async fn empty_light_copies(&self) -> Result<CleanupDto>;
    async fn unused_web_media(&self) -> Result<Vec<WebFileDto>>;
    async fn remove_web_media(&self, ids: Vec<String>) -> Result<CleanupDto>;
    async fn ai_calls(&self) -> Result<Vec<AiCallDto>>;
    async fn graphics(&self) -> Result<Option<GraphicsDto>>;
    async fn diagnostics(&self, language: LanguageDto) -> Result<String>;
    async fn save_diagnostics(&self, path: String, content: String) -> Result<()>;
}
