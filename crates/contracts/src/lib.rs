mod angles;
mod effects;
mod error;
mod events;
mod examples;
mod model;
mod nesting;
mod options;
mod services;
mod voice;
mod web;

pub use angles::AngleDto;
pub use effects::{
    BlendDto, EffectChangeDto, EffectDto, EffectKindDto, EffectParameterDto, EffectPresetDto,
    EffectPresetService, EffectValueDto, MoveDto,
};
pub use error::{Result, ServiceError, SetupError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use examples::{CaptionUseDto, ExampleChoiceDto, ExampleDto, ExampleService};
pub use model::*;
pub use nesting::NestedDto;
pub use options::{Area, ClipType, Level, ToolOption, Words, option, options};
pub use services::{
    AiEditService, AnalysisService, BoxStream, DictationService, EventStream, ExportService,
    JobService, MediaLibraryService, PlaybackService, ProjectService, SettingsService,
    SetupService, TimelineService, VoiceService,
};
pub use voice::VoiceScriptDto;
pub use web::{
    CreditDto, LicenseTermsDto, WebItemDto, WebKindDto, WebMediaService, WebPageDto, WebQueryDto,
    WebSourceDto,
};

pub const CONTRACT_VERSION: u32 = 1;
