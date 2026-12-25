mod angles;
mod error;
mod events;
mod model;
mod services;

pub use angles::AngleDto;
pub use error::{Result, ServiceError, SetupError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use model::*;
pub use services::{
    AiEditService, AnalysisService, BoxStream, DictationService, EventStream, ExportService,
    JobService, MediaLibraryService, PlaybackService, ProjectService, SettingsService,
    SetupService, TimelineService,
};

pub const CONTRACT_VERSION: u32 = 1;
