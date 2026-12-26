use crate::error::{Result, SetupError};
use crate::events::EventEnvelope;
use crate::formats::FileFormatDto;
use crate::model::{
    AiConnectionDto, AiModelDto, AiRequestDto, AiSettingsDto, AnalysisDto, AssetDto, BriefDto,
    DownloadDto, EditorialProfileDto, ExportDto, HabitDto, JobId, JobStatusDto, PlaybackStateDto,
    PreferenceDto, ProjectSummary, SetupDto, TextStyleDto, ThumbnailDto, TimelineCommandDto,
    TimelineDto,
};
use crate::sound::LevelsDto;
use crate::voice::VoiceScriptDto;
use async_trait::async_trait;
use futures_core::Stream;
use std::pin::Pin;
use std::sync::Arc;
use uuid::Uuid;

pub type BoxStream<T> = Pin<Box<dyn Stream<Item = T> + Send>>;

#[async_trait]
pub trait ProjectService: Send + Sync {
    async fn create(&self, name: String) -> Result<ProjectSummary>;
    async fn list(&self) -> Result<Vec<ProjectSummary>>;
}

#[async_trait]
pub trait MediaLibraryService: Send + Sync {
    async fn import(&self, project: Uuid, paths: Vec<String>) -> Result<JobId>;
    async fn assets(&self, project: Uuid) -> Result<Vec<AssetDto>>;
    async fn thumbnail(&self, project: Uuid, asset: Uuid, at_ticks: i64) -> Result<ThumbnailDto>;
    async fn prepare_preview(&self, project: Uuid, asset: Uuid) -> Result<Option<JobId>>;
    async fn waveform(&self, project: Uuid, asset: Uuid) -> Result<Vec<u8>>;
}

pub trait PlaybackService: Send + Sync {
    fn open(&self, project: Uuid) -> Result<()>;
    fn open_nested(&self, project: Uuid, sequence: Uuid) -> Result<()>;
    fn open_source(&self, project: Uuid, asset: Uuid) -> Result<()>;
    fn play(&self);
    fn pause(&self);
    fn seek(&self, ticks: i64);
    fn state(&self) -> PlaybackStateDto;
    fn levels(&self) -> LevelsDto {
        LevelsDto::default()
    }
}

#[async_trait]
pub trait AnalysisService: Send + Sync {
    async fn analyze(&self, project: Uuid, asset: Uuid) -> Result<JobId>;
    async fn analysis(&self, asset: Uuid) -> Result<AnalysisDto>;
}

#[async_trait]
pub trait AiEditService: Send + Sync {
    async fn generate_draft(&self, project: Uuid, brief: BriefDto) -> Result<JobId>;
    async fn refine(&self, project: Uuid, request: String) -> Result<JobId>;
    async fn write_script(&self, project: Uuid, brief: BriefDto) -> Result<JobId>;
    async fn preview_outbound(&self, project: Uuid, request: AiRequestDto) -> Result<String>;
}

#[async_trait]
pub trait TimelineService: Send + Sync {
    async fn snapshot(&self, project: Uuid) -> Result<Arc<TimelineDto>>;
    async fn apply(
        &self,
        project: Uuid,
        expected_revision: u64,
        commands: Vec<TimelineCommandDto>,
    ) -> Result<Arc<TimelineDto>>;
    async fn follow_face(&self, project: Uuid, clip: Uuid) -> Result<Arc<TimelineDto>>;
    async fn create_multicam(&self, project: Uuid, recordings: Vec<Uuid>) -> Result<JobId>;
    async fn stabilise(&self, project: Uuid, clip: Uuid, strength_percent: f32) -> Result<JobId>;
    async fn mask_face(&self, project: Uuid, clip: Uuid) -> Result<Arc<TimelineDto>>;
    async fn copy(&self, project: Uuid, clips: Vec<Uuid>) -> Result<String>;
    async fn undo(&self, project: Uuid) -> Result<Arc<TimelineDto>>;
    async fn redo(&self, project: Uuid) -> Result<Arc<TimelineDto>>;
}

#[async_trait]
pub trait ExportService: Send + Sync {
    async fn export(&self, project: Uuid, options: ExportDto) -> Result<JobId>;
    async fn export_formats(&self) -> Result<Vec<FileFormatDto>>;
}

#[async_trait]
pub trait JobService: Send + Sync {
    async fn status(&self, job: JobId) -> Result<JobStatusDto>;
    async fn cancel(&self, job: JobId) -> Result<()>;
    async fn watch(&self, job: JobId) -> Result<BoxStream<JobStatusDto>>;
}

#[async_trait]
pub trait SettingsService: Send + Sync {
    async fn profile(&self) -> Result<Option<EditorialProfileDto>>;
    async fn save_profile(&self, profile: EditorialProfileDto) -> Result<()>;
    async fn cloud_consent(&self) -> Result<bool>;
    async fn set_cloud_consent(&self, granted: bool) -> Result<()>;
    async fn ai_settings(&self) -> Result<AiSettingsDto>;
    async fn save_ai_settings(&self, settings: AiSettingsDto) -> Result<()>;
    async fn ai_models(&self, connection: AiConnectionDto) -> Result<Vec<String>>;
    async fn save_brand(&self, style: TextStyleDto) -> Result<()>;
    async fn preferences(&self) -> Result<Vec<PreferenceDto>>;
    async fn use_preference(&self, habit: HabitDto) -> Result<()>;
    async fn forget_preference(&self, habit: HabitDto) -> Result<()>;
    async fn test_ai(&self, model: AiModelDto) -> Result<u64>;
}

pub trait EventStream: Send + Sync {
    fn subscribe(&self) -> BoxStream<EventEnvelope>;
}

#[async_trait]
pub trait SetupService: Send + Sync {
    fn current(&self) -> SetupDto;
    fn save(&self, setup: SetupDto) -> std::result::Result<(), SetupError>;
    fn restart(&self) -> std::result::Result<(), SetupError>;
    fn speech_model_bytes(&self) -> u64;
    fn download_speech_model(&self, data_folder: String) -> BoxStream<DownloadDto>;
    async fn newer_version(&self) -> Option<String>;
    fn show_newer_version(&self);
}

#[async_trait]
pub trait DictationService: Send + Sync {
    async fn start_dictation(&self) -> Result<()>;
    async fn finish_dictation(&self) -> Result<String>;
    async fn cancel_dictation(&self);
}

#[async_trait]
pub trait VoiceService: Send + Sync {
    async fn voice_script(&self, project: Uuid) -> Result<VoiceScriptDto>;
    async fn save_voice_script(&self, project: Uuid, script: VoiceScriptDto) -> Result<()>;
    async fn attach_voice(&self, project: Uuid, path: String, at_ticks: i64) -> Result<JobId>;
}
