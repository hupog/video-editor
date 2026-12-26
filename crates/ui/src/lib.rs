mod app;
mod assistants;
mod easing;
mod editor;
mod examples;
mod focus;
mod grading;
mod inspector;
mod keys;
mod lanes;
mod menu;
mod monitor;
mod multicam;
mod nested;
mod profile;
mod scopes;
mod setup;
mod shortcuts;
mod source;
mod style;
mod texts;
mod timeline;
mod voice;
mod web;

use contracts::{
    AiEditService, AnalysisService, DictationService, EffectPresetService, EventStream,
    ExampleService, ExportService, JobService, MediaLibraryService, PlaybackService,
    ProjectService, SettingsService, SetupService, TimelineService, VoiceService, WebMediaService,
};
use std::sync::Arc;
use video_surface::VideoSurface;

pub trait Services:
    ProjectService
    + MediaLibraryService
    + AnalysisService
    + AiEditService
    + TimelineService
    + ExportService
    + JobService
    + SettingsService
    + PlaybackService
    + DictationService
    + VoiceService
    + EventStream
    + WebMediaService
    + ExampleService
    + EffectPresetService
{
}

impl<T> Services for T where
    T: ProjectService
        + MediaLibraryService
        + AnalysisService
        + AiEditService
        + TimelineService
        + ExportService
        + JobService
        + SettingsService
        + PlaybackService
        + DictationService
        + VoiceService
        + EventStream
        + WebMediaService
        + ExampleService
        + EffectPresetService
{
}

pub(crate) type SharedServices = Arc<dyn Services>;

pub fn run(
    services: Arc<dyn Services>,
    surface: Arc<dyn VideoSurface>,
    setup: Arc<dyn SetupService>,
) -> iced::Result {
    app::run(services, surface, setup)
}

pub fn run_setup(setup: Arc<dyn SetupService>) -> iced::Result {
    setup::run(setup)
}

pub fn show_start_error(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Editor de vídeo")
        .set_description(message)
        .show();
}
