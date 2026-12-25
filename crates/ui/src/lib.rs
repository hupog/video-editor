mod app;
mod assistants;
mod editor;
mod inspector;
mod keys;
mod menu;
mod monitor;
mod profile;
mod style;
mod texts;
mod timeline;

use contracts::{
    AiEditService, AnalysisService, EventStream, ExportService, JobService, MediaLibraryService,
    PlaybackService, ProjectService, SettingsService, TimelineService,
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
    + EventStream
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
        + EventStream
{
}

pub(crate) type SharedServices = Arc<dyn Services>;

pub fn run(services: Arc<dyn Services>, surface: Arc<dyn VideoSurface>) -> iced::Result {
    app::run(services, surface)
}

pub fn show_start_error(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Editor de vídeo")
        .set_description(message)
        .show();
}
