mod angles;
mod error;
mod events;
mod examples;
mod model;
mod nesting;
mod options;
mod platforms;
mod posts;
mod services;
mod voice;
mod web;

pub use angles::AngleDto;
pub use error::{Result, ServiceError, SetupError};
pub use events::{EventEnvelope, IntegrationEvent};
pub use examples::{CaptionUseDto, ExampleChoiceDto, ExampleDto, ExampleService, RatingDto};
pub use model::*;
pub use nesting::NestedDto;
pub use options::{Area, ClipType, Level, ToolOption, Words, option, options};
pub use platforms::{ContainerDto, LengthNotice, PlatformDto, Preset, VideoCodecDto};
pub use posts::{PostDto, PostService, hashtags, letters};
pub use services::{
    AiEditService, AnalysisService, BoxStream, DictationService, EventStream, ExportService,
    JobService, MediaLibraryService, PlaybackService, ProjectService, SettingsService,
    SetupService, TimelineService, VoiceService,
};
pub use voice::VoiceScriptDto;
pub use web::{
    CreditDto, LicenseTermsDto, WebItemDto, WebKindDto, WebMediaService, WebPageDto, WebQueryDto,
    WebSourceDto, credits_block,
};

pub const CONTRACT_VERSION: u32 = 1;
