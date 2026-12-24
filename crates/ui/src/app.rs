use crate::SharedServices;
use crate::editor::{self, Editor};
use crate::keys::{Shortcut, shortcut};
use crate::profile::{self, Profile};
use crate::style;
use crate::texts::Language;
use contracts::{EditorialProfileDto, ProjectSummary, Result};
use iced::widget::{Column, button, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Event, Fill, Size, Subscription, Task, event, window};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;
use video_surface::VideoSurface;

const WINDOW: Size = Size::new(1500.0, 920.0);

#[derive(Clone, Debug)]
enum Message {
    Editor(editor::Message),
    Projects(Result<Vec<ProjectSummary>>),
    NameTyped(String),
    Create,
    Created(Result<ProjectSummary>),
    Open(Uuid),
    ProfileLoaded(Result<Option<EditorialProfileDto>>),
    ConsentLoaded(Result<bool>),
    Profile(profile::Message),
    ProfileSaved(Result<()>),
    LanguageChanged,
    Frame,
    Resized(Size),
    Key(Shortcut),
    Dropped(PathBuf),
}

struct App {
    services: SharedServices,
    surface: Arc<dyn VideoSurface>,
    language: Language,
    size: Size,
    projects: Vec<ProjectSummary>,
    name: String,
    profile: Profile,
    notice: Option<String>,
    editor: Option<Editor>,
}

pub(crate) fn run(services: SharedServices, surface: Arc<dyn VideoSurface>) -> iced::Result {
    iced::application(
        move || App::new(Arc::clone(&services), Arc::clone(&surface)),
        App::update,
        App::view,
    )
    .title(App::title)
    .theme(|_: &App| style::theme())
    .subscription(App::subscription)
    .window_size(WINDOW)
    .run()
}

fn listen(event: Event, status: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Keyboard(event) if status == event::Status::Ignored => {
            shortcut(&event).map(Message::Key)
        }
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        Event::Window(window::Event::Resized(size) | window::Event::Opened { size, .. }) => {
            Some(Message::Resized(size))
        }
        _ => None,
    }
}

impl App {
    fn new(services: SharedServices, surface: Arc<dyn VideoSurface>) -> (Self, Task<Message>) {
        let app = Self {
            services,
            surface,
            language: Language::default(),
            size: WINDOW,
            projects: Vec::new(),
            name: String::new(),
            profile: Profile::default(),
            notice: None,
            editor: None,
        };
        let services = Arc::clone(&app.services);
        let profile = Task::perform(
            async move { services.profile().await },
            Message::ProfileLoaded,
        );
        let services = Arc::clone(&app.services);
        let consent = Task::perform(
            async move { services.cloud_consent().await },
            Message::ConsentLoaded,
        );
        let task = Task::batch([app.load_projects(), profile, consent]);
        (app, task)
    }

    fn title(&self) -> String {
        self.language.pick("Editor de vídeo", "Video editor").into()
    }

    fn load_projects(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::perform(async move { services.list().await }, Message::Projects)
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(listen);
        if self.editor.is_some() {
            Subscription::batch([events, window::frames().map(|_| Message::Frame)])
        } else {
            events
        }
    }

    fn open(&mut self, project: ProjectSummary) -> Task<Message> {
        let (editor, task) = Editor::open(
            Arc::clone(&self.services),
            Arc::clone(&self.surface),
            project,
            self.size,
            self.language,
        );
        self.editor = Some(editor);
        task.map(Message::Editor)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Editor(editor::Message::Leave) => {
                self.services.pause();
                self.editor = None;
                let services = Arc::clone(&self.services);
                let consent = Task::perform(
                    async move { services.cloud_consent().await },
                    Message::ConsentLoaded,
                );
                return Task::batch([self.load_projects(), consent]);
            }
            Message::Editor(message) => return self.edit(message),
            Message::Key(shortcut) => {
                return self.edit(editor::Message::Shortcut(shortcut));
            }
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
            Message::ProfileLoaded(Ok(profile)) => self.profile.load(profile.unwrap_or_default()),
            Message::ConsentLoaded(Ok(consent)) => self.profile.consent = consent,
            Message::Profile(message) => return self.edit_profile(message),
            Message::ProfileSaved(Ok(())) => {
                let saved = self.language.pick("Perfil guardado.", "Profile saved.");
                self.notice = Some(saved.into());
            }
            Message::Projects(Err(error))
            | Message::Created(Err(error))
            | Message::ConsentLoaded(Err(error))
            | Message::ProfileLoaded(Err(error))
            | Message::ProfileSaved(Err(error)) => {
                self.notice = Some(self.language.error(&error));
            }
            Message::LanguageChanged => self.language = self.language.other(),
        }
        Task::none()
    }

    fn edit(&mut self, message: editor::Message) -> Task<Message> {
        self.editor.as_mut().map_or_else(Task::none, |editor| {
            editor.update(message, self.language).map(Message::Editor)
        })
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
            profile::Message::ConsentChanged(granted) => Task::perform(
                async move {
                    services.set_cloud_consent(granted).await?;
                    services.cloud_consent().await
                },
                Message::ConsentLoaded,
            ),
            other => {
                self.notice = None;
                self.profile.update(other);
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        match &self.editor {
            Some(editor) => editor.view(self.language).map(Message::Editor),
            None => self.start(),
        }
    }

    fn start(&self) -> Element<'_, Message> {
        let language = self.language;
        let ready = !self.name.trim().is_empty();
        let list = self
            .projects
            .iter()
            .fold(Column::new().spacing(6), |list, project| {
                list.push(
                    button(text(&project.name).size(14))
                        .width(Fill)
                        .padding(10)
                        .style(style::quiet)
                        .on_press(Message::Open(project.id)),
                )
            });
        let projects = column![
            row![
                text(language.pick("Tus vídeos", "Your videos"))
                    .size(22)
                    .width(Fill),
                button(text(language.pick("English", "Español")).size(12))
                    .style(style::quiet)
                    .on_press(Message::LanguageChanged),
            ]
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
        let mut page = row![
            container(projects)
                .padding(20)
                .width(Fill)
                .height(Fill)
                .style(style::panel),
            self.profile.view(language).map(Message::Profile),
        ]
        .spacing(12)
        .padding(12);
        if let Some(notice) = &self.notice {
            page = page.push(text(notice).size(12).width(160));
        }
        page.into()
    }
}
