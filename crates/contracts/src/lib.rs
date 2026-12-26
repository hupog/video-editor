mod angles;
mod error;
mod events;
mod examples;
mod model;
mod nesting;
mod services;
mod support;
mod voice;
mod web;

pub use angles::AngleDto;
pub use error::{Result, ServiceError, SetupError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use examples::{CaptionUseDto, ExampleChoiceDto, ExampleDto, ExampleService};
pub use model::*;
pub use nesting::NestedDto;
pub use services::{
    AiEditService, AnalysisService, BoxStream, DictationService, EventStream, ExportService,
    JobService, MediaLibraryService, PlaybackService, ProjectService, SettingsService,
    SetupService, TimelineService, VoiceService,
};
pub use support::{
    AiCallDto, AiOutcomeDto, AiPurposeDto, CleanupDto, GraphicsDto, SpaceDto, SupportService,
    WebFileDto, size_label,
};
pub use voice::VoiceScriptDto;
pub use web::{
    CreditDto, LicenseTermsDto, WebItemDto, WebKindDto, WebMediaService, WebPageDto, WebQueryDto,
    WebSourceDto,
};

pub const CONTRACT_VERSION: u32 = 1;
