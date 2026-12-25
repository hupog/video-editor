mod error;
mod events;
mod model;
mod services;
mod web;

pub use error::{Result, ServiceError, SetupError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use model::*;
pub use services::{
    AiEditService, AnalysisService, BoxStream, DictationService, EventStream, ExportService,
    JobService, MediaLibraryService, PlaybackService, ProjectService, SettingsService,
    SetupService, TimelineService,
};
pub use web::{
    CreditDto, LicenseTermsDto, WebItemDto, WebKindDto, WebMediaService, WebPageDto, WebQueryDto,
    WebSourceDto,
};

pub const CONTRACT_VERSION: u32 = 1;
