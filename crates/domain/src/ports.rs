use crate::brand::BrandKit;
use crate::color::ColorLook;
use crate::effects::EffectPreset;
use crate::encoding::{Encoding, VideoCodec};
use crate::examples::Example;
use crate::habits::Preference;
use crate::history::Revision;
use crate::ids::{AssetId, ColorStepId, ExampleId, ProjectId, TrackId, VersionId};
use crate::media::{Analysis, Asset, MediaInfo};
use crate::project::{
    AiChoices, Brief, Connection, DraftRecord, EditorialProfile, HistoryChange, ModelChoice,
    Project, StoredProject, Version, VoiceScript,
};
use crate::publishing::Post;
use crate::steady::CameraPath;
use crate::time::{TimeCode, TimeRange};
use crate::timeline::Timeline;
use crate::toolbox::{ToolDefaults, ToolView};
use crate::web::Credit;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use thiserror::Error;

#[derive(Clone, Debug, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("not found")]
    NotFound,
    #[error("the project changed since revision {0:?}")]
    Stale(Revision),
    #[error("stored data has unsupported version {0}")]
    UnsupportedVersion(u32),
    #[error("the disk is full")]
    DiskFull,
    #[error("storage failed")]
    Failed(#[source] Box<dyn std::error::Error + Send + Sync>),
}

pub type ListChange<'a, T> = &'a mut dyn FnMut(&mut Vec<T>) -> bool;

pub trait SettingsRepository: Send + Sync {
    fn profile(&self) -> Result<Option<EditorialProfile>, StorageError>;
    fn save_profile(&self, profile: &EditorialProfile) -> Result<(), StorageError>;
    fn cloud_consent(&self) -> Result<bool, StorageError>;
    fn set_cloud_consent(&self, granted: bool) -> Result<(), StorageError>;
    fn ai_choices(&self) -> Result<Option<AiChoices>, StorageError>;
    fn save_ai_choices(&self, choices: &AiChoices) -> Result<(), StorageError>;
    fn preferences(&self) -> Result<Vec<Preference>, StorageError>;
    fn save_preferences(&self, preferences: &[Preference]) -> Result<(), StorageError>;
    fn brand(&self) -> Result<Option<BrandKit>, StorageError>;
    fn save_brand(&self, brand: &BrandKit) -> Result<(), StorageError>;
    fn last_draft(&self, project: ProjectId) -> Result<Option<Timeline>, StorageError>;
    fn save_last_draft(&self, project: ProjectId, draft: &Timeline) -> Result<(), StorageError>;
    fn versions(&self, project: ProjectId) -> Result<Vec<Version>, StorageError>;
    fn version(&self, id: VersionId) -> Result<Option<Timeline>, StorageError>;
    fn save_version(
        &self,
        project: ProjectId,
        version: &Version,
        timeline: &Timeline,
    ) -> Result<(), StorageError>;
    fn forget_version(&self, project: ProjectId, id: VersionId) -> Result<(), StorageError>;
    fn credit(&self, content_hash: &str) -> Result<Option<Credit>, StorageError>;
    fn save_credit(&self, content_hash: &str, credit: &Credit) -> Result<(), StorageError>;
    fn voice_script(&self, project: ProjectId) -> Result<Option<VoiceScript>, StorageError>;
    fn save_voice_script(
        &self,
        project: ProjectId,
        script: &VoiceScript,
    ) -> Result<(), StorageError>;
    fn tool_view(&self, project: ProjectId) -> Result<Option<ToolView>, StorageError>;
    fn save_tool_view(&self, project: ProjectId, view: &ToolView) -> Result<(), StorageError>;
    fn tool_defaults(&self) -> Result<Option<ToolDefaults>, StorageError>;
    fn save_tool_defaults(&self, defaults: &ToolDefaults) -> Result<(), StorageError>;
    fn posts(&self, project: ProjectId) -> Result<Vec<Post>, StorageError>;
    fn save_posts(&self, project: ProjectId, posts: &[Post]) -> Result<(), StorageError>;
    fn effect_presets(&self) -> Result<Vec<EffectPreset>, StorageError>;
    fn change_effect_presets(
        &self,
        change: ListChange<'_, EffectPreset>,
    ) -> Result<bool, StorageError>;
    fn color_looks(&self) -> Result<Vec<ColorLook>, StorageError>;
    fn change_color_looks(&self, change: ListChange<'_, ColorLook>) -> Result<bool, StorageError>;
    fn stills(&self, project: ProjectId) -> Result<Vec<Still>, StorageError>;
    fn change_stills(
        &self,
        project: ProjectId,
        change: ListChange<'_, Still>,
    ) -> Result<bool, StorageError>;
}

pub trait ProjectRepository: Send + Sync {
    fn create(&self, project: &Project, timeline: &Timeline) -> Result<(), StorageError>;
    fn list(&self) -> Result<Vec<Project>, StorageError>;
    fn load(&self, id: ProjectId) -> Result<StoredProject, StorageError>;
    fn commit(
        &self,
        id: ProjectId,
        expected: Revision,
        timeline: &Timeline,
        cursor: usize,
        change: &HistoryChange,
    ) -> Result<(), StorageError>;
    fn add_asset(&self, project: ProjectId, asset: &Asset) -> Result<AssetId, StorageError>;
    fn asset_path(&self, content_hash: &str) -> Result<Option<PathBuf>, StorageError>;
    fn assets(&self, project: ProjectId) -> Result<Vec<Asset>, StorageError>;
    fn save_analysis(&self, asset: AssetId, analysis: &Analysis) -> Result<(), StorageError>;
    fn analysis(&self, asset: AssetId) -> Result<Option<Analysis>, StorageError>;
    fn record_draft(&self, project: ProjectId, draft: &DraftRecord) -> Result<(), StorageError>;
    fn last_brief(&self, project: ProjectId) -> Result<Option<Brief>, StorageError>;
}

pub trait ExampleRepository: Send + Sync {
    fn examples(&self) -> Result<Vec<Example>, StorageError>;
    fn save_example(&self, example: &Example) -> Result<(), StorageError>;
    fn forget_example(&self, id: ExampleId) -> Result<(), StorageError>;
}

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("cancelled")]
    Cancelled,
    #[error("there is no microphone")]
    NoMicrophone,
    #[error("no speech model is configured")]
    NoSpeechModel,
    #[error("this file is not supported: {0}")]
    Unsupported(String),
    #[error("the picture has too many pixels")]
    TooLarge,
    #[error("the disk is full")]
    DiskFull,
    #[error("no shared sound: {0}")]
    NoSharedSound(String),
    #[error("{context}")]
    Failed {
        context: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

pub trait MediaProbe: Send + Sync {
    fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError>;
}

pub trait FontReader: Send + Sync {
    fn font_name(&self, data: &[u8]) -> Option<String>;
}

pub trait MediaAnalyzer: Send + Sync {
    fn analyze(
        &self,
        asset: &Asset,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<Analysis, MediaError>;
    fn beats(&self, asset: &Asset, cancel: &CancelFlag) -> Result<Vec<TimeCode>, MediaError>;
}

#[derive(Clone, Debug)]
pub struct ExportRequest {
    pub timeline: Arc<Timeline>,
    pub assets: HashMap<AssetId, Asset>,
    pub output: PathBuf,
    pub loudness: Option<f64>,
    pub encoding: Encoding,
    pub range: Option<TimeRange>,
}

pub trait VideoExporter: Send + Sync {
    fn codecs(&self) -> Vec<VideoCodec> {
        vec![VideoCodec::H264]
    }

    fn export(
        &self,
        request: &ExportRequest,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<(), MediaError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub width: f32,
}

pub trait FaceFinder: Send + Sync {
    fn faces(
        &self,
        asset: &Asset,
        times: &[TimeCode],
        cancel: &CancelFlag,
    ) -> Result<Vec<Vec<Face>>, MediaError>;
}

pub trait CameraMeter: Send + Sync {
    fn camera_path(
        &self,
        asset: &Asset,
        range: TimeRange,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<CameraPath, MediaError>;
}

pub trait SoundMatcher: Send + Sync {
    fn offsets(
        &self,
        recordings: &[Asset],
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<Vec<TimeCode>, MediaError>;
}

pub trait MediaPreview: Send + Sync {
    fn thumbnail(&self, asset: &Asset, at: TimeCode) -> Result<Thumbnail, MediaError>;
    fn close_thumbnails(&self) {}
    fn waveform(&self, asset: &Asset, cancel: &CancelFlag) -> Result<Vec<u8>, MediaError>;
    fn frame(
        &self,
        timeline: &Timeline,
        assets: &HashMap<AssetId, Asset>,
        at: TimeCode,
    ) -> Result<Thumbnail, MediaError>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaybackState {
    pub playing: bool,
    pub position: TimeCode,
}

pub trait Dictation: Send + Sync {
    fn start(&self) -> Result<(), MediaError>;
    fn finish(&self) -> Result<String, MediaError>;
    fn cancel(&self);
}

pub type LightCopies = HashMap<AssetId, PathBuf>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels {
    pub tracks: Vec<(TrackId, [f32; 2])>,
    pub master: [f32; 2],
    pub overloaded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Still {
    pub name: String,
    pub at: TimeCode,
    pub timeline: Timeline,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Compared {
    WithoutColor,
    Still(Arc<Still>, HashMap<AssetId, Asset>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub with: Compared,
    pub split: f32,
}

pub trait PlaybackEngine: Send + Sync {
    fn show(&self, timeline: Arc<Timeline>, assets: HashMap<AssetId, Asset>, light: LightCopies);
    fn play(&self);
    fn pause(&self);
    fn seek(&self, to: TimeCode);
    fn state(&self) -> PlaybackState;
    fn compare(&self, comparison: Option<Comparison>);
    fn reveal(&self, step: Option<ColorStepId>);
    fn levels(&self) -> Levels {
        Levels::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssistantTurn {
    pub calls: Vec<ToolCall>,
    pub native: Value,
    pub usage: Usage,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChatMessage {
    User(String),
    Assistant(AssistantTurn),
    ToolResults(Vec<ToolResult>),
}

#[derive(Clone, Debug)]
pub struct ChatRequest {
    pub system: String,
    pub tools: Vec<ToolSpec>,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Error)]
pub enum AiError {
    #[error("the provider rejected the credentials")]
    Unauthorized,
    #[error("the model is not available")]
    UnknownModel,
    #[error("the provider is busy")]
    RateLimited { retry_after_ms: Option<u64> },
    #[error("the provider cannot be reached")]
    Unavailable,
    #[error("the provider took too long")]
    Timeout,
    #[error("the model declined the request")]
    Refused,
    #[error("the reply was incomplete: {0}")]
    Incomplete(String),
    #[error("unexpected provider reply: {0}")]
    Protocol(String),
}

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn model(&self) -> &str;
    fn is_remote(&self) -> bool;
    async fn converse(&self, request: &ChatRequest) -> Result<AssistantTurn, AiError>;
}

#[async_trait]
pub trait AiConnections: Send + Sync {
    fn connect(&self, choice: &ModelChoice) -> Result<Arc<dyn AiProvider>, AiError>;
    fn lighter(&self, choice: ModelChoice) -> ModelChoice {
        choice
    }
    async fn models(&self, connection: Connection) -> Result<Vec<String>, AiError>;
}
