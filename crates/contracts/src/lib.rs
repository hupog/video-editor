mod error;
mod events;
mod model;
mod services;

pub use error::{Result, ServiceError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use model::{
    AnalysisDto, AssetDto, BriefDto, ClipDto, ClipEdge, ClipKind, EditorialProfileDto, JobId,
    JobKind, JobOutcome, JobState, JobStatusDto, ProjectSummary, SegmentDto, TICKS_PER_SECOND,
    TimelineCommandDto, TimelineDto, TrackDto, TrackType, TrimStyle,
};
pub use services::{
    AiEditService, AnalysisService, BoxStream, EventStream, ExportService, JobService,
    MediaLibraryService, ProjectService, SettingsService, TimelineService,
};

pub const CONTRACT_VERSION: u32 = 1;
