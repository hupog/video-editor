use crate::SharedServices;
use crate::editor::{self, Editor};
use crate::keys::{Shortcut, shortcut};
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
    ProfileTyped(Field, String),
    ProfileSaved(Result<()>),
    SaveProfile,
    LanguageChanged,
    Frame,
    Resized(Size),
    Key(Shortcut),
    Dropped(PathBuf),
}

#[derive(Clone, Copy, Debug)]
enum Field {
    Role,
    Audience,
    Tone,
    CallToAction,
}

struct App {
    services: SharedServices,
    surface: Arc<dyn VideoSurface>,
    language: Language,
    size: Size,
    projects: Vec<ProjectSummary>,
    name: String,
    profile: EditorialProfileDto,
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
            profile: EditorialProfileDto::default(),
            notice: None,
            editor: None,
        };
        let services = Arc::clone(&app.services);
        let profile = Task::perform(
            async move { services.profile().await },
            Message::ProfileLoaded,
        );
        let task = Task::batch([app.load_projects(), profile]);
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
                return self.load_projects();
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
            Message::ProfileLoaded(Ok(profile)) => self.profile = profile.unwrap_or_default(),
            Message::ProfileTyped(field, value) => self.type_profile(field, value),
            Message::SaveProfile => {
                let services = Arc::clone(&self.services);
                let profile = self.profile.clone();
                return Task::perform(
                    async move { services.save_profile(profile).await },
                    Message::ProfileSaved,
                );
            }
            Message::ProfileSaved(Ok(())) => {
                let saved = self.language.pick("Perfil guardado.", "Profile saved.");
                self.notice = Some(saved.into());
            }
            Message::Projects(Err(error))
            | Message::Created(Err(error))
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

    fn type_profile(&mut self, field: Field, value: String) {
        match field {
            Field::Role => self.profile.role = value,
            Field::Audience => self.profile.audience = value,
            Field::Tone => self.profile.tone = value,
            Field::CallToAction => self.profile.calls_to_action = vec![value],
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
            self.profile_panel(),
        ]
        .spacing(12)
        .padding(12);
        if let Some(notice) = &self.notice {
            page = page.push(text(notice).size(12).width(160));
        }
        page.into()
    }

    fn profile_panel(&self) -> Element<'_, Message> {
        let language = self.language;
        let field = |label: &'static str, value: &str, field: Field| {
            column![
                text(label).size(12).color(style::MUTED),
                text_input("", value)
                    .on_input(move |value| Message::ProfileTyped(field, value))
                    .size(14),
            ]
            .spacing(4)
        };
        let action = self
            .profile
            .calls_to_action
            .first()
            .map_or("", String::as_str);
        let content = column![
            text(language.pick("Tu perfil", "Your profile")).size(18),
            text(language.pick(
                "La IA lo usa para adaptar los borradores.",
                "The assistant uses it to adapt the drafts."
            ))
            .size(12)
            .color(style::MUTED),
            field(
                language.pick("Puesto", "Role"),
                &self.profile.role,
                Field::Role
            ),
            field(
                language.pick("Público", "Audience"),
                &self.profile.audience,
                Field::Audience
            ),
            field(
                language.pick("Tono", "Tone"),
                &self.profile.tone,
                Field::Tone
            ),
            field(
                language.pick("Llamada a la acción", "Call to action"),
                action,
                Field::CallToAction
            ),
            button(text(language.pick("Guardar perfil", "Save profile")).size(13))
                .style(style::quiet)
                .on_press(Message::SaveProfile),
        ]
        .spacing(12);
        container(content)
            .padding(20)
            .width(340)
            .height(Fill)
            .style(style::panel)
            .into()
    }
}
