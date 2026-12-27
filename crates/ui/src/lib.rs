mod app;
mod assistants;
mod brand;
mod captions;
mod coloring;
mod delivery;
mod easing;
mod editor;
mod examples;
mod exchange;
mod file_names;
mod focus;
mod grading;
mod inspector;
mod keys;
mod lanes;
mod menu;
mod meters;
mod monitor;
mod montage;
mod multicam;
mod nested;
mod posts;
mod profile;
mod project_canvas;
mod rhythm;
mod scopes;
mod setup;
mod shortcuts;
mod source;
mod style;
mod support;
mod texts;
mod timeline;
mod toolbox;
mod voice;
mod watch;
mod web;

use contracts::{
    AiEditService, AnalysisService, BrandService, ColorService, DictationService,
    EffectPresetService, EventStream, ExampleService, ExchangeService, ExportService, JobService,
    MediaLibraryService, MontageService, PlaybackService, PostService, ProjectService,
    RhythmService, SettingsService, SetupService, SubtitleService, SupportService, TimelineService,
    ToolboxService, VoiceService, WebMediaService,
};
use std::sync::Arc;
use video_surface::VideoSurface;

pub trait Services:
    ProjectService
    + MediaLibraryService
    + AnalysisService
    + AiEditService
    + TimelineService
    + MontageService
    + ExportService
    + JobService
    + SettingsService
    + PlaybackService
    + DictationService
    + VoiceService
    + EventStream
    + WebMediaService
    + ExampleService
    + ToolboxService
    + RhythmService
    + SupportService
    + BrandService
    + PostService
    + EffectPresetService
    + ColorService
    + ExchangeService
    + SubtitleService
{
}

impl<T> Services for T where
    T: ProjectService
        + MediaLibraryService
        + AnalysisService
        + AiEditService
        + TimelineService
        + MontageService
        + ExportService
        + JobService
        + SettingsService
        + PlaybackService
        + DictationService
        + VoiceService
        + EventStream
        + WebMediaService
        + ExampleService
        + ToolboxService
        + RhythmService
        + SupportService
        + BrandService
        + PostService
        + EffectPresetService
        + ColorService
        + ExchangeService
        + SubtitleService
{
}

pub type Finished = iced::Result;

pub(crate) type SharedServices = Arc<dyn Services>;

pub fn run(
    services: Arc<dyn Services>,
    surface: Arc<dyn VideoSurface>,
    setup: Arc<dyn SetupService>,
    after_loss: bool,
) -> Finished {
    app::run(services, surface, setup, after_loss)
}

pub fn run_setup(setup: Arc<dyn SetupService>) -> iced::Result {
    setup::run(setup)
}

pub fn has_no_graphics(finished: &Finished) -> bool {
    matches!(finished, Err(iced::Error::GraphicsCreationFailed(_)))
}

pub fn show_graphics_error(setup: &dyn SetupService) {
    let problem = [
        "Este equipo no puede dibujar la ventana: la tarjeta gráfica no responde y Windows no ofrece otra forma de hacerlo. Tus proyectos están guardados. Actualiza el controlador de la tarjeta gráfica, reinicia el equipo y vuelve a abrir la aplicación.",
        "This computer cannot draw the window: the graphics card does not respond and the system offers no other way. Your projects are saved. Update the driver of the graphics card, restart the computer and open the application again.",
    ];
    show_start_problem(setup, problem);
}

pub fn show_start_problem(setup: &dyn SetupService, [spanish, english]: [&'static str; 2]) {
    let language = texts::Language::from(setup.current().language);
    show_start_error(language.pick(spanish, english));
}

pub fn show_start_error(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Editor de vídeo")
        .set_description(message)
        .show();
}
