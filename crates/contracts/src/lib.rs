mod error;
mod events;
mod model;
mod services;

pub use error::{Result, ServiceError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use model::*;
pub use services::{
    AiEditService, AnalysisService, BoxStream, EventStream, ExportService, JobService,
    MediaLibraryService, PlaybackService, ProjectService, SettingsService, TimelineService,
};

pub const CONTRACT_VERSION: u32 = 1;
