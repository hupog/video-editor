use crate::focus::{self, button, control};
use crate::style;
use crate::texts::Language;
use contracts::{DownloadDto, SetupDto, SetupError, SetupService};
use iced::task::Handle;
use iced::widget::{
    Column, checkbox, column, container, progress_bar, row, scrollable, text, text_input,
};
use iced::{Center, Element, Fill, Size, Task};
use std::path::PathBuf;
use std::sync::Arc;

const WINDOW: Size = Size::new(720.0, 640.0);

pub(crate) type SharedSetup = Arc<dyn SetupService>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    DataFolder,
    SpeechModel,
    OllamaUrl,
    LightCopies,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Typed(Field, String),
    Browse(Field),
    Browsed(Field, Option<PathBuf>),
    LanguageChanged,
    AnnounceChosen(bool),
    Download,
    Downloading(DownloadDto),
    StopDownload,
    Save,
}

pub(crate) struct Form {
    services: SharedSetup,
    values: SetupDto,
    failure: Option<SetupError>,
    first_run: bool,
    download: Download,
}

#[derive(Default)]
enum Download {
    #[default]
    Idle,
    Running {
        done: u64,
        _task: Handle,
    },
    Failed,
}

const fn megabytes(bytes: u64) -> u64 {
    bytes / 1_000_000
}

const fn explain(error: SetupError, language: Language) -> &'static str {
    match error {
        SetupError::DataFolder => language.pick(
            "No se puede escribir en esa carpeta. Elige otra.",
            "That folder is not writable. Pick another one.",
        ),
        SetupError::SpeechModel => language.pick(
            "No encuentro el archivo del modelo de voz. Elígelo o deja el campo vacío.",
            "The speech model file was not found. Pick it or leave the field empty.",
        ),
        SetupError::OllamaUrl => language.pick(
            "La dirección de Ollama no es válida. Debe empezar por http.",
            "The Ollama address is not valid. It must start with http.",
        ),
        SetupError::LightCopies => language.pick(
            "El espacio para copias ligeras tiene que ser de 1 GB como mínimo.",
            "The space for light copies must be at least 1 GB.",
        ),
        SetupError::NotSaved => language.pick(
            "No se han podido guardar los ajustes.",
            "The settings could not be saved.",
        ),
        SetupError::NotRestarted => language.pick(
            "Ajustes guardados. Cierra la aplicación y vuelve a abrirla.",
            "Settings saved. Close the application and open it again.",
        ),
    }
}

async fn browse(field: Field) -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new();
    let chosen = match field {
        Field::DataFolder => dialog.pick_folder().await,
        _ => dialog.add_filter("Whisper", &["bin"]).pick_file().await,
    };
    chosen.map(|chosen| chosen.path().to_owned())
}

impl Form {
    pub(crate) fn new(services: SharedSetup, first_run: bool) -> Self {
        Self {
            values: services.current(),
            services,
            failure: None,
            first_run,
            download: Download::Idle,
        }
    }

    pub(crate) fn language(&self) -> Language {
        self.values.language.into()
    }

    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Typed(field, value) => {
                self.failure = None;
                match field {
                    Field::DataFolder => self.values.data_folder = value,
                    Field::SpeechModel => {
                        self.values.speech_model = Some(value).filter(|value| !value.is_empty());
                    }
                    Field::OllamaUrl => self.values.ollama_url = value,
                    Field::LightCopies => {
                        self.values.light_copies_gb = value.parse().unwrap_or_default();
                    }
                }
            }
            Message::Browsed(field, Some(path)) => {
                let path = path.to_string_lossy().into_owned();
                return self.update(Message::Typed(field, path));
            }
            Message::Browsed(_, None) => {}
            Message::Browse(field) => {
                return Task::perform(browse(field), move |path| Message::Browsed(field, path));
            }
            Message::LanguageChanged => {
                self.values.language = self.language().other().into();
            }
            Message::AnnounceChosen(announce) => self.values.announce_versions = announce,
            Message::Download => {
                self.failure = None;
                let steps = self
                    .services
                    .download_speech_model(self.values.data_folder.clone());
                let (task, handle) = Task::run(steps, Message::Downloading).abortable();
                self.download = Download::Running {
                    done: 0,
                    _task: handle.abort_on_drop(),
                };
                return task;
            }
            Message::Downloading(step) => match step {
                DownloadDto::Running { done_bytes } => {
                    if let Download::Running { done, .. } = &mut self.download {
                        *done = done_bytes;
                    }
                }
                DownloadDto::Ready { path } => {
                    self.download = Download::Idle;
                    return self.update(Message::Typed(Field::SpeechModel, path));
                }
                DownloadDto::Failed => self.download = Download::Failed,
            },
            Message::StopDownload => self.download = Download::Idle,
            Message::Save => {
                let saved = self
                    .services
                    .save(self.values.clone())
                    .and_then(|()| self.services.restart());
                match saved {
                    Ok(()) => return iced::exit(),
                    Err(error) => self.failure = Some(error),
                }
            }
        }
        Task::none()
    }

    pub(crate) fn view(&self) -> Element<'_, Message> {
        let language = self.language();
        let pick = |spanish, english| language.pick(spanish, english);
        let mut content = Column::new().spacing(20);
        if self.first_run {
            content = content.push(
                row![
                    text(pick("Antes de empezar", "Before you start"))
                        .size(22)
                        .width(Fill),
                    button(text(pick("English", "Español")).size(12))
                        .style(style::quiet)
                        .on_press(Message::LanguageChanged),
                ]
                .align_y(Center),
            );
            content = content.push(
                text(pick(
                    "Revisa estos datos. Podrás cambiarlos cuando quieras en Ajustes.",
                    "Check these values. You can change them at any time in Settings.",
                ))
                .size(13)
                .style(style::muted),
            );
        }
        content = content
            .push(field(
                pick("Carpeta de tus proyectos", "Folder for your projects"),
                pick(
                    "Aquí se guardan los proyectos. Los vídeos se quedan donde están. Si cambias de carpeta, los proyectos anteriores siguen en la otra.",
                    "Projects are stored here. Your videos stay where they are. If you change the folder, earlier projects stay in the previous one.",
                ),
                &self.values.data_folder,
                Field::DataFolder,
                language,
            ))
            .push(field(
                pick("Modelo de voz (Whisper)", "Speech model (Whisper)"),
                pick(
                    "Archivo .bin que transcribe lo que se dice, en tu equipo. Sin él puedes montar a mano, pero no analizar vídeos ni usar la IA.",
                    "The .bin file that transcribes speech on your computer. Without it you can edit by hand, but not analyze videos or use the AI.",
                ),
                self.values.speech_model.as_deref().unwrap_or_default(),
                Field::SpeechModel,
                language,
            ))
            .push(self.download_view())
            .push(field(
                pick("Dirección de Ollama", "Ollama address"),
                pick(
                    "Solo hace falta para usar IA en este equipo.",
                    "Only needed to run the AI on this computer.",
                ),
                &self.values.ollama_url,
                Field::OllamaUrl,
                language,
            ))
            .push(self.light_copies_field())
            .push(
                control(
                    checkbox(self.values.announce_versions)
                        .label(pick(
                            "Avisar cuando haya una versión nueva (consulta GitHub al abrir)",
                            "Tell me about new versions (asks GitHub when opening)",
                        ))
                        .text_size(13)
                        .on_toggle(Message::AnnounceChosen),
                )
                .press(Some(Message::AnnounceChosen(!self.values.announce_versions))),
            );
        if let Some(error) = self.failure {
            content = content.push(text(explain(error, language)).size(13).style(text::danger));
        }
        let save = if self.first_run {
            pick("Empezar", "Start")
        } else {
            pick("Guardar y reiniciar", "Save and restart")
        };
        let busy = matches!(self.download, Download::Running { .. });
        let changed = self.first_run || self.values != self.services.current();
        column![
            scrollable(content.padding([0, 12])).height(Fill),
            button(text(save).size(13))
                .style(style::chosen)
                .on_press_maybe((changed && !busy).then_some(Message::Save)),
        ]
        .spacing(12)
        .into()
    }

    fn light_copies_field(&self) -> Element<'_, Message> {
        let pick = |spanish, english| self.language().pick(spanish, english);
        let limit = Some(self.values.light_copies_gb).filter(|limit| *limit > 0);
        field(
            pick(
                "Espacio máximo para copias ligeras (GB)",
                "Most space for light copies (GB)",
            ),
            pick(
                "Son copias pequeñas de los vídeos grandes. Al pasar de aquí se borran las menos usadas y se rehacen cuando hacen falta.",
                "They are small copies of large videos. Above this, the least used ones are deleted and made again when needed.",
            ),
            &limit.map_or_default(|limit| limit.to_string()),
            Field::LightCopies,
            self.language(),
        )
    }

    fn download_view(&self) -> Element<'_, Message> {
        let pick = |spanish, english| self.language().pick(spanish, english);
        let total = self.services.speech_model_bytes();
        let start = |label: &'static str| {
            button(text(format!("{label} ({} MB)", megabytes(total))).size(12))
                .style(style::quiet)
                .on_press(Message::Download)
        };
        match &self.download {
            Download::Running { done, .. } => {
                let (done, total) = (megabytes(*done), megabytes(total));
                let count = |value| u16::try_from(value).map_or(0.0, f32::from);
                row![
                    progress_bar(0.0..=count(total), count(done)).girth(8),
                    text(format!("{done} / {total} MB")).size(12),
                    button(text(pick("Cancelar", "Cancel")).size(12))
                        .style(style::quiet)
                        .on_press(Message::StopDownload),
                ]
                .spacing(12)
                .align_y(Center)
                .into()
            }
            Download::Failed => row![
                text(pick(
                    "No se ha podido descargar. Comprueba la conexión y el espacio libre.",
                    "The download failed. Check your connection and the free space.",
                ))
                .size(12)
                .style(text::danger)
                .width(Fill),
                start(pick("Reintentar", "Try again")),
            ]
            .spacing(12)
            .align_y(Center)
            .into(),
            Download::Idle if self.values.speech_model.is_some() => column![].into(),
            Download::Idle => start(pick(
                "Descargar el recomendado",
                "Download the suggested one",
            ))
            .into(),
        }
    }
}

fn field<'a>(
    title: &'static str,
    detail: &'static str,
    value: &str,
    field: Field,
    language: Language,
) -> Element<'a, Message> {
    let mut entry = row![
        text_input("", value)
            .on_input(move |value| Message::Typed(field, value))
            .size(13)
    ]
    .spacing(8)
    .align_y(Center);
    if matches!(field, Field::DataFolder | Field::SpeechModel) {
        entry = entry.push(
            button(text(language.pick("Elegir…", "Browse…")).size(12))
                .style(style::quiet)
                .on_press(Message::Browse(field)),
        );
    }
    column![
        text(title).size(14),
        text(detail).size(12).style(style::muted),
        entry,
    ]
    .spacing(6)
    .into()
}

fn page(form: &Form) -> Element<'_, Message> {
    let page = container(form.view()).padding(24).width(Fill).height(Fill);
    focus::scope("setup", page)
}

pub(crate) fn run(services: SharedSetup) -> iced::Result {
    iced::application(
        move || Form::new(Arc::clone(&services), true),
        Form::update,
        page,
    )
    .title(|form: &Form| {
        form.language()
            .pick("Editor de vídeo", "Video editor")
            .to_owned()
    })
    .theme(|form: &Form| style::theme(form.values.theme))
    .window_size(WINDOW)
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{BoxStream, LanguageDto, ThemeDto};
    use iced_test::simulator;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    struct Fake(Mutex<Option<SetupDto>>);

    #[async_trait::async_trait]
    impl SetupService for Fake {
        fn current(&self) -> SetupDto {
            SetupDto {
                language: LanguageDto::Spanish,
                data_folder: "proposed".into(),
                speech_model: None,
                ollama_url: "http://localhost".into(),
                panels: Vec::new(),
                theme: ThemeDto::Dark,
                shortcuts: BTreeMap::new(),
                announce_versions: true,
                light_copies_gb: 20,
            }
        }

        fn save(&self, setup: SetupDto) -> Result<(), SetupError> {
            if setup.data_folder == "refused" {
                return Err(SetupError::DataFolder);
            }
            *self.0.lock().unwrap() = Some(setup);
            Ok(())
        }

        fn restart(&self) -> Result<(), SetupError> {
            Ok(())
        }

        fn speech_model_bytes(&self) -> u64 {
            574_041_195
        }

        fn download_speech_model(&self, _: String) -> BoxStream<DownloadDto> {
            Box::pin(futures_util::stream::pending())
        }

        async fn newer_version(&self) -> Option<String> {
            None
        }

        fn show_newer_version(&self) {}
    }

    fn press(form: &mut Form, label: &str) {
        let mut screen = simulator(form.view());
        screen.click(label).unwrap();
        let messages: Vec<_> = screen.into_messages().collect();
        for message in messages {
            drop(form.update(message));
        }
    }

    #[test]
    fn the_first_run_saves_what_the_user_chose() {
        let fake = Arc::new(Fake(Mutex::default()));
        let mut form = Form::new(fake.clone(), true);
        drop(form.update(Message::Typed(Field::DataFolder, "refused".into())));
        press(&mut form, "Empezar");
        let mut screen = simulator(form.view());
        let refused = explain(SetupError::DataFolder, Language::Spanish);
        assert!(screen.find(refused).is_ok());
        drop(screen);
        drop(form.update(Message::Typed(Field::DataFolder, "mine".into())));
        press(&mut form, "Empezar");
        let saved = fake.0.lock().unwrap().clone().unwrap();
        assert_eq!(saved.data_folder, "mine");
        assert_eq!(saved.speech_model, None);
    }

    #[test]
    fn the_space_for_light_copies_is_a_number_of_gigabytes() {
        let mut form = Form::new(Arc::new(Fake(Mutex::default())), false);
        drop(form.update(Message::Typed(Field::LightCopies, "50".into())));
        assert_eq!(form.values.light_copies_gb, 50);
        assert!(simulator(form.view()).find("50").is_ok());
        drop(form.update(Message::Typed(Field::LightCopies, "many".into())));
        assert_eq!(form.values.light_copies_gb, 0);
    }

    #[test]
    fn a_downloaded_model_is_used_and_starting_waits_for_it() {
        let fake = Arc::new(Fake(Mutex::default()));
        let mut form = Form::new(fake.clone(), true);
        press(&mut form, "Descargar el recomendado (574 MB)");
        let half = DownloadDto::Running {
            done_bytes: 287_000_000,
        };
        drop(form.update(Message::Downloading(half)));
        assert!(simulator(form.view()).find("287 / 574 MB").is_ok());
        press(&mut form, "Empezar");
        assert!(fake.0.lock().unwrap().is_none());
        let ready = DownloadDto::Ready {
            path: "model.bin".into(),
        };
        drop(form.update(Message::Downloading(ready)));
        press(&mut form, "Empezar");
        let saved = fake.0.lock().unwrap().clone().unwrap();
        assert_eq!(saved.speech_model.as_deref(), Some("model.bin"));
    }

    #[test]
    fn a_failed_download_is_explained_and_can_be_repeated() {
        let mut form = Form::new(Arc::new(Fake(Mutex::default())), true);
        press(&mut form, "Descargar el recomendado (574 MB)");
        drop(form.update(Message::Downloading(DownloadDto::Failed)));
        assert!(simulator(form.view()).find("Reintentar (574 MB)").is_ok());
    }
}
