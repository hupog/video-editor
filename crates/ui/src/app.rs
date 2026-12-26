use crate::SharedServices;
use crate::assistants::{self, Assistants};
use crate::brand::{self, Brand};
use crate::editor::{self, Editor};
use crate::examples::{self, Examples};
use crate::focus::{self, button, choices};
use crate::keys::{Keys, Shortcut};
use crate::monitor::Monitor;
use crate::profile::{self, Profile};
use crate::setup::{self, Form, SharedSetup};
use crate::shortcuts::{self, Shortcuts};
use crate::style;
use crate::support::{self, Support};
use crate::texts::Language;
use contracts::{EditorialProfileDto, ProjectSummary, Result, SetupDto, ThemeDto};
use iced::keyboard;
use iced::widget::{
    Column, column, container, opaque, row, scrollable, shader, stack, text, text_input,
};
use iced::{Center, Element, Event, Fill, Size, Subscription, Task, event, window};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;
use video_surface::VideoSurface;

const GRAPHICS_CHECK: Duration = Duration::from_secs(2);
const WINDOW: Size = Size::new(1500.0, 920.0);

#[derive(Clone, Debug)]
enum Message {
    Editor(editor::Message),
    Projects(Result<Vec<ProjectSummary>>),
    NameTyped(String),
    Create,
    Created(Result<ProjectSummary>),
    Open(Uuid),
    Duplicate(Uuid),
    Duplicated(Result<ProjectSummary>),
    ProfileLoaded(Result<Option<EditorialProfileDto>>),
    Assistants(assistants::Message),
    Examples(examples::Message),
    Brand(brand::Message),
    TabChosen(Tab),
    AssistantsClosed,
    Profile(profile::Message),
    ProfileSaved(Result<()>),
    Setup(setup::Message),
    LanguageChanged,
    ThemeChanged,
    Shortcuts(shortcuts::Message),
    Support(support::Message),
    GraphicsChecked,
    NewVersion(Option<String>),
    NewVersionShown,
    Frame,
    Resized(Size),
    Key(keyboard::Event),
    Dropped(PathBuf),
    Closing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Profile,
    Examples,
    Assistants,
    Shortcuts,
    Setup,
    Brand,
}

struct App {
    services: SharedServices,
    surface: Arc<dyn VideoSurface>,
    setup: SharedSetup,
    form: Form,
    shortcuts: Shortcuts,
    new_version: Option<String>,
    language: Language,
    size: Size,
    projects: Vec<ProjectSummary>,
    name: String,
    profile: Profile,
    assistants: Assistants,
    examples: Examples,
    support: Support,
    brand: Brand,
    tab: Tab,
    choosing_ai: bool,
    notice: Option<String>,
    editor: Option<Editor>,
}

pub(crate) fn run(
    services: SharedServices,
    surface: Arc<dyn VideoSurface>,
    setup: SharedSetup,
    after_loss: bool,
) -> iced::Result {
    iced::application(
        move || {
            App::new(
                Arc::clone(&services),
                Arc::clone(&surface),
                Arc::clone(&setup),
                after_loss,
            )
        },
        App::update,
        App::view,
    )
    .title(App::title)
    .theme(|app: &App| style::theme(app.setup.current().theme))
    .subscription(App::subscription)
    .window_size(WINDOW)
    .exit_on_close_request(false)
    .run()
}

fn listen(event: Event, status: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Keyboard(event) if status == event::Status::Ignored => Some(Message::Key(event)),
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        Event::Window(window::Event::Resized(size) | window::Event::Opened { size, .. }) => {
            Some(Message::Resized(size))
        }
        _ => None,
    }
}

fn learned(found: contracts::Result<Vec<contracts::PreferenceDto>>) -> Message {
    let found = found.unwrap_or_else(|error| {
        tracing::warn!(%error, "the learned habits were not loaded");
        Vec::new()
    });
    Message::Profile(profile::Message::Learned(found))
}

impl App {
    fn new(
        services: SharedServices,
        surface: Arc<dyn VideoSurface>,
        setup: SharedSetup,
        after_loss: bool,
    ) -> (Self, Task<Message>) {
        let form = Form::new(Arc::clone(&setup), false);
        let current = setup.current();
        let news = if current.announce_versions {
            let setup = Arc::clone(&setup);
            Task::perform(
                async move { setup.newer_version().await },
                Message::NewVersion,
            )
        } else {
            Task::none()
        };
        let app = Self {
            shortcuts: Shortcuts::new(Keys::new(current.shortcuts)),
            new_version: None,
            setup,
            language: form.language(),
            form,
            services,
            surface,
            size: WINDOW,
            projects: Vec::new(),
            name: String::new(),
            profile: Profile::default(),
            assistants: Assistants::default(),
            examples: Examples::default(),
            support: Support::new(after_loss),
            brand: Brand::default(),
            tab: Tab::default(),
            choosing_ai: false,
            notice: None,
            editor: None,
        };
        let services = Arc::clone(&app.services);
        let profile = Task::perform(
            async move { services.profile().await },
            Message::ProfileLoaded,
        );
        let task = Task::batch([
            app.load_projects(),
            profile,
            app.load_learned(),
            app.load_assistants(),
            Support::load(&app.services).map(Message::Support),
            app.load_brand(),
            news,
        ]);
        (app, task)
    }

    fn title(&self) -> String {
        self.language.pick("Editor de vídeo", "Video editor").into()
    }

    fn duplicate(&self, id: Uuid) -> Task<Message> {
        let found = self.projects.iter().find(|project| project.id == id);
        let Some(project) = found else {
            return Task::none();
        };
        let kept: String = project.name.chars().take(70).collect();
        let name = format!("{kept} ({})", self.language.pick("copia", "copy"));
        let services = Arc::clone(&self.services);
        Task::perform(
            async move { services.duplicate(id, name).await },
            Message::Duplicated,
        )
    }

    fn load_projects(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::perform(async move { services.list().await }, Message::Projects)
    }

    fn remember(&mut self, setup: SetupDto) {
        if let Err(error) = self.setup.save(setup) {
            tracing::warn!(%error, "the settings were not saved");
        }
        self.form = Form::new(Arc::clone(&self.setup), false);
    }

    fn remember_panels(&mut self) {
        let Some(editor) = &self.editor else {
            return;
        };
        let current = self.setup.current();
        let panels = editor.layout();
        if panels != current.panels {
            self.remember(SetupDto { panels, ..current });
        }
    }

    fn load_assistants(&self) -> Task<Message> {
        Assistants::load(&self.services).map(Message::Assistants)
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = Subscription::batch([
            event::listen_with(listen),
            window::close_requests().map(|_| Message::Closing),
            iced::time::every(GRAPHICS_CHECK).map(|_| Message::GraphicsChecked),
        ]);
        match &self.editor {
            Some(editor) => {
                let frames = editor.frames().map(|()| Message::Frame);
                Subscription::batch([events, frames])
            }
            None => events,
        }
    }

    fn open(&mut self, project: ProjectSummary) -> Task<Message> {
        let (editor, task) = Editor::open(
            Arc::clone(&self.services),
            Arc::clone(&self.surface),
            project,
            self.size,
            self.language,
            &self.setup.current().panels,
        );
        self.editor = Some(editor);
        task.map(Message::Editor)
    }

    fn load_examples(&self) -> Task<Message> {
        Examples::load(&self.services).map(Message::Examples)
    }

    fn load_brand(&self) -> Task<Message> {
        Brand::load(&self.services).map(Message::Brand)
    }

    fn leave(&mut self) -> Task<Message> {
        self.services.pause();
        self.remember_panels();
        let quiet = self
            .editor
            .as_mut()
            .map_or_else(Task::none, Editor::stop_listening)
            .map(Message::Editor);
        self.editor = None;
        Task::batch([
            quiet,
            self.load_projects(),
            self.load_assistants(),
            self.load_examples(),
            self.load_brand(),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.surface.is_lost() {
            self.remember_panels();
            return iced::exit();
        }
        match message {
            Message::GraphicsChecked => {}
            Message::Support(message) => {
                let changed = self.support.update(&self.services, self.language, message);
                return changed.map(Message::Support);
            }
            Message::Editor(editor::Message::Leave) => return self.leave(),
            Message::Editor(editor::Message::ChooseAssistants) => {
                self.choosing_ai = true;
                return self.load_assistants();
            }
            Message::Key(event) => return self.key(&event),
            Message::Dropped(_) if self.choosing_ai => {}
            Message::AssistantsClosed => self.choosing_ai = false,
            Message::TabChosen(tab) => {
                self.tab = tab;
                let space = Support::load(&self.services).map(Message::Support);
                return Task::batch([self.load_learned(), self.load_examples(), space]);
            }
            Message::Setup(message) => return self.form.update(message).map(Message::Setup),
            Message::Assistants(message) => return self.edit_assistants(message),
            Message::Examples(message) => {
                let changed = self.examples.update(&self.services, message);
                return changed.map(Message::Examples);
            }
            Message::Brand(message) => {
                let changed = self.brand.update(&self.services, message);
                return changed.map(Message::Brand);
            }
            Message::Editor(message) => return self.edit(message),
            Message::Dropped(path) => {
                return self.edit(editor::Message::FilesChosen(vec![path]));
            }
            Message::Frame => {
                if let Some(editor) = &mut self.editor {
                    editor.frame();
                }
            }
            Message::Resized(size) => {
                self.size = size;
                if let Some(editor) = &mut self.editor {
                    editor.resized(size);
                }
            }
            Message::Projects(Ok(projects)) => self.projects = projects,
            Message::NameTyped(name) => self.name = name,
            Message::Create => {
                let services = Arc::clone(&self.services);
                let name = std::mem::take(&mut self.name);
                return Task::perform(async move { services.create(name).await }, Message::Created);
            }
            Message::Created(Ok(project)) => return self.open(project),
            Message::Open(id) => {
                let found = self.projects.iter().find(|project| project.id == id);
                if let Some(project) = found.cloned() {
                    return self.open(project);
                }
            }
            Message::Duplicate(id) => return self.duplicate(id),
            Message::Duplicated(Ok(_)) => return self.load_projects(),
            Message::ProfileLoaded(Ok(profile)) => self.profile.load(profile.unwrap_or_default()),
            Message::Profile(message) => return self.edit_profile(message),
            Message::ProfileSaved(Ok(())) => {
                let saved = self.language.pick("Perfil guardado.", "Profile saved.");
                self.notice = Some(saved.into());
            }
            Message::Projects(Err(error))
            | Message::Created(Err(error))
            | Message::Duplicated(Err(error))
            | Message::ProfileLoaded(Err(error))
            | Message::ProfileSaved(Err(error)) => {
                self.notice = Some(self.language.error(&error));
            }
            Message::LanguageChanged => {
                self.language = self.language.other();
                self.remember(SetupDto {
                    language: self.language.into(),
                    ..self.setup.current()
                });
            }
            Message::ThemeChanged => self.change_theme(),
            Message::Shortcuts(message) => {
                self.shortcuts.update(&message);
                self.remember_shortcuts();
            }
            Message::NewVersion(version) => self.new_version = version,
            Message::NewVersionShown => self.setup.show_newer_version(),
            Message::Closing => {
                self.remember_panels();
                return iced::exit();
            }
        }
        Task::none()
    }

    fn edit_assistants(&mut self, message: assistants::Message) -> Task<Message> {
        if matches!(&message, assistants::Message::Loaded(Ok(chosen)) if chosen.is_off()) {
            self.tab = Tab::Assistants;
        }
        self.assistants
            .update(&self.services, message)
            .map(Message::Assistants)
    }

    fn key(&mut self, event: &keyboard::Event) -> Task<Message> {
        if self.editor.is_none() {
            if self.shortcuts.heard(event) {
                self.remember_shortcuts();
            }
            return Task::none();
        }
        match self.shortcuts.keys.shortcut(event) {
            Some(Shortcut::Dismiss) if self.choosing_ai => {
                self.choosing_ai = false;
                Task::none()
            }
            Some(shortcut) if !self.choosing_ai => self.edit(editor::Message::Shortcut(shortcut)),
            _ => Task::none(),
        }
    }

    fn change_theme(&mut self) {
        let current = self.setup.current();
        let theme = match current.theme {
            ThemeDto::Dark => ThemeDto::Light,
            ThemeDto::Light => ThemeDto::Dark,
        };
        self.remember(SetupDto { theme, ..current });
    }

    fn remember_shortcuts(&mut self) {
        let current = self.setup.current();
        let shortcuts = self.shortcuts.keys.custom();
        if shortcuts != current.shortcuts {
            self.remember(SetupDto {
                shortcuts,
                ..current
            });
        }
    }

    fn edit(&mut self, message: editor::Message) -> Task<Message> {
        self.editor.as_mut().map_or_else(Task::none, |editor| {
            editor.update(message, self.language).map(Message::Editor)
        })
    }

    fn load_learned(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::perform(async move { services.preferences().await }, learned)
    }

    fn edit_profile(&mut self, message: profile::Message) -> Task<Message> {
        let services = Arc::clone(&self.services);
        match message {
            profile::Message::Save => {
                let profile = self.profile.finished();
                Task::perform(
                    async move { services.save_profile(profile).await },
                    Message::ProfileSaved,
                )
            }
            profile::Message::Use(habit) => {
                let change = async move {
                    services.use_preference(habit).await?;
                    services.preferences().await
                };
                Task::perform(change, learned)
            }
            profile::Message::Forget(habit) => {
                let change = async move {
                    services.forget_preference(habit).await?;
                    services.preferences().await
                };
                Task::perform(change, learned)
            }
            other => {
                self.notice = None;
                self.profile.update(other);
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        match &self.editor {
            Some(editor) => {
                let page = editor
                    .view(self.language, &self.assistants, &self.shortcuts.keys)
                    .map(Message::Editor);
                let page = if self.choosing_ai {
                    stack![page, self.assistants_window()]
                } else {
                    stack![page]
                };
                focus::scope("editor", page)
            }
            None => focus::scope("start", self.start()),
        }
    }

    fn assistants_window(&self) -> Element<'_, Message> {
        let close = button(text(self.language.pick("Listo", "Done")).size(13))
            .style(style::chosen)
            .on_press(Message::AssistantsClosed);
        let title = self.language.pick("Ajustes de IA", "AI settings");
        let window = column![
            text(title).size(18),
            self.assistants.view(self.language).map(Message::Assistants),
            close,
        ]
        .spacing(12);
        let window = container(window)
            .id(focus::DIALOG)
            .padding(20)
            .width(620)
            .height(680)
            .style(style::panel);
        opaque(
            container(window)
                .center(Fill)
                .padding(20)
                .style(style::shade),
        )
    }

    fn setup_page(&self) -> Element<'_, Message> {
        let page = if self.support.is_shown() {
            self.support.view(self.language).map(Message::Support)
        } else {
            self.form.view().map(Message::Setup)
        };
        column![
            self.support.switch(self.language).map(Message::Support),
            page
        ]
        .spacing(12)
        .into()
    }

    fn settings(&self) -> Element<'_, Message> {
        let tab = |label, tab| {
            button(text(label).size(13))
                .style(style::toggle(self.tab == tab))
                .on_press(Message::TabChosen(tab))
        };
        let tabs = row![
            tab(
                self.language.pick("Tu perfil", "Your profile"),
                Tab::Profile
            ),
            tab(self.language.pick("Ejemplos", "Examples"), Tab::Examples),
            tab(
                self.language.pick("Ajustes de IA", "AI settings"),
                Tab::Assistants
            ),
            tab(self.language.pick("Atajos", "Shortcuts"), Tab::Shortcuts),
            tab(self.language.pick("Ajustes", "Settings"), Tab::Setup),
            tab(self.language.pick("Marca", "Brand"), Tab::Brand),
        ]
        .spacing(6)
        .wrap()
        .vertical_spacing(6);
        let content = match self.tab {
            Tab::Profile => self.profile.view(self.language).map(Message::Profile),
            Tab::Examples => self.examples.page(self.language).map(Message::Examples),
            Tab::Assistants => self.assistants.view(self.language).map(Message::Assistants),
            Tab::Shortcuts => self.shortcuts.view(self.language).map(Message::Shortcuts),
            Tab::Setup => self.setup_page(),
            Tab::Brand => self.brand.page(self.language).map(Message::Brand),
        };
        container(column![choices(tabs), content].spacing(16))
            .padding(16)
            .width(480)
            .height(Fill)
            .style(style::panel)
            .into()
    }

    fn start(&self) -> Element<'_, Message> {
        let language = self.language;
        let ready = !self.name.trim().is_empty();
        let list = self
            .projects
            .iter()
            .fold(Column::new().spacing(6), |list, project| {
                list.push(
                    row![
                        button(text(&project.name).size(14))
                            .width(Fill)
                            .padding(10)
                            .style(style::quiet)
                            .on_press(Message::Open(project.id)),
                        button(text(language.pick("Duplicar", "Duplicate")).size(12))
                            .style(style::quiet)
                            .on_press(Message::Duplicate(project.id)),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
            });
        let other_theme = match self.setup.current().theme {
            ThemeDto::Dark => language.pick("Tema claro", "Light theme"),
            ThemeDto::Light => language.pick("Tema oscuro", "Dark theme"),
        };
        let mut projects = column![
            row![
                text(language.pick("Tus vídeos", "Your videos"))
                    .size(22)
                    .width(Fill),
                button(text(other_theme).size(12))
                    .style(style::quiet)
                    .on_press(Message::ThemeChanged),
                button(text(language.pick("English", "Español")).size(12))
                    .style(style::quiet)
                    .on_press(Message::LanguageChanged),
            ]
            .spacing(6)
            .align_y(Center),
            row![
                text_input(
                    language.pick("Nombre del vídeo nuevo", "Name of the new video"),
                    &self.name
                )
                .on_input(Message::NameTyped)
                .on_submit_maybe(ready.then_some(Message::Create)),
                button(text(language.pick("Crear", "Create")).size(14))
                    .style(style::chosen)
                    .on_press_maybe(ready.then_some(Message::Create)),
            ]
            .spacing(8),
            scrollable(list).height(Fill),
        ]
        .spacing(16);
        if let Some(version) = &self.new_version {
            let ready = language.pick("Ya está disponible la versión", "New version available:");
            projects = projects.push(
                row![
                    text(format!("{ready} {version}")).size(13).width(Fill),
                    button(text(language.pick("Descargar", "Download")).size(12))
                        .style(style::chosen)
                        .on_press(Message::NewVersionShown),
                ]
                .align_y(Center),
            );
        }
        for notice in self.support.graphics_notices(language) {
            projects = projects.push(text(notice).size(13));
        }
        projects = projects.push(
            shader(Monitor(Arc::clone(&self.surface)))
                .width(1)
                .height(1),
        );
        let mut page = row![
            container(projects)
                .padding(20)
                .width(Fill)
                .height(Fill)
                .style(style::panel),
            self.settings(),
        ]
        .spacing(12)
        .padding(12);
        if let Some(notice) = &self.notice {
            page = page.push(text(notice).size(12).width(160));
        }
        page.into()
    }
}

#[cfg(test)]
mod flow;
