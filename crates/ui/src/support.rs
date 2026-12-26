use crate::SharedServices;
use crate::focus::{button, choices};
use crate::style;
use crate::texts::Language;
use contracts::{
    AiCallDto, AiOutcomeDto, CleanupDto, GraphicsDto, Result, ServiceError, SpaceDto, WebFileDto,
    size_label,
};
use iced::widget::{Column, column, container, row, scrollable, text};
use iced::{Center, Element, Fill, Font, Task};
use std::path::PathBuf;
use std::sync::Arc;

const SHOWN_CALLS: usize = 10;

#[derive(Clone, Debug)]
pub(crate) struct Found {
    space: SpaceDto,
    calls: Vec<AiCallDto>,
    unused: Vec<WebFileDto>,
    graphics: Option<GraphicsDto>,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Shown(bool),
    Loaded(Result<Found>),
    Empty,
    Cleaned(Result<CleanupDto>),
    AskAboutWeb(bool),
    RemoveWeb,
    Describe,
    Described(Result<String>),
    CloseReport,
    ChooseFile,
    FileChosen(Option<PathBuf>),
    Saved(Result<()>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Idle,
    Asking,
    Working,
}

enum Notice {
    Cleaned { freed_bytes: u64, kept: usize },
    Busy,
    Saved,
    Failed(ServiceError),
}

#[derive(Default)]
pub(crate) struct Support {
    is_shown: bool,
    after_loss: bool,
    found: Option<Found>,
    step: Step,
    report: Option<String>,
    notice: Option<Notice>,
}

async fn look(services: SharedServices) -> Result<Found> {
    Ok(Found {
        graphics: services.graphics().await?,
        space: services.space().await?,
        calls: services.ai_calls().await?,
        unused: services.unused_web_media().await?,
    })
}

async fn choose_place() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_file_name("video-editor-diagnostico.txt")
        .add_filter("TXT", &["txt"])
        .save_file()
        .await
        .map(|file| file.path().to_owned())
}

fn note<'a>(content: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(12).style(style::muted).into()
}

fn action<'a>(label: &'static str, message: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(12))
        .style(style::quiet)
        .on_press_maybe(message)
        .into()
}

impl Support {
    pub(crate) fn new(after_loss: bool) -> Self {
        Self {
            after_loss,
            ..Self::default()
        }
    }

    pub(crate) const fn is_shown(&self) -> bool {
        self.is_shown
    }

    pub(crate) fn load(services: &SharedServices) -> Task<Message> {
        Task::perform(look(Arc::clone(services)), Message::Loaded)
    }

    pub(crate) fn update(
        &mut self,
        services: &SharedServices,
        language: Language,
        message: Message,
    ) -> Task<Message> {
        let services = Arc::clone(services);
        match message {
            Message::Shown(is_shown) => {
                self.is_shown = is_shown;
                self.step = Step::Idle;
                self.notice = None;
                return Self::load(&services);
            }
            Message::Loaded(Ok(found)) => {
                self.step = Step::Idle;
                self.found = Some(found);
            }
            Message::Empty => {
                self.step = Step::Working;
                let work = async move { services.empty_light_copies().await };
                return Task::perform(work, Message::Cleaned);
            }
            Message::AskAboutWeb(is_asking) => {
                self.step = if is_asking { Step::Asking } else { Step::Idle };
                self.notice = None;
            }
            Message::RemoveWeb => {
                self.step = Step::Working;
                let unused = self.found.iter().flat_map(|found| &found.unused);
                let ids = unused.map(|file| file.id.clone()).collect();
                let work = async move { services.remove_web_media(ids).await };
                return Task::perform(work, Message::Cleaned);
            }
            Message::Cleaned(Ok(done)) => {
                self.notice = Some(match done {
                    CleanupDto::Done { freed_bytes, kept } => Notice::Cleaned { freed_bytes, kept },
                    CleanupDto::Busy => Notice::Busy,
                });
                return Self::load(&services);
            }
            Message::Describe => {
                self.step = Step::Working;
                let work = async move { services.diagnostics(language.into()).await };
                return Task::perform(work, Message::Described);
            }
            Message::Described(Ok(report)) => {
                self.step = Step::Idle;
                self.notice = None;
                self.report = Some(report);
            }
            Message::CloseReport => self.report = None,
            Message::ChooseFile => return Task::perform(choose_place(), Message::FileChosen),
            Message::FileChosen(Some(path)) => {
                let Some(content) = self.report.clone() else {
                    return Task::none();
                };
                let path = path.to_string_lossy().into_owned();
                let work = async move { services.save_diagnostics(path, content).await };
                return Task::perform(work, Message::Saved);
            }
            Message::FileChosen(None) => {}
            Message::Saved(Ok(())) => {
                self.report = None;
                self.notice = Some(Notice::Saved);
            }
            Message::Loaded(Err(error))
            | Message::Cleaned(Err(error))
            | Message::Described(Err(error))
            | Message::Saved(Err(error)) => {
                self.step = Step::Idle;
                self.notice = Some(Notice::Failed(error));
            }
        }
        Task::none()
    }

    pub(crate) fn graphics_notices(&self, language: Language) -> Vec<&'static str> {
        let mut notices = Vec::new();
        if self.after_loss {
            notices.push(language.pick(
                "La tarjeta gráfica dejó de responder y la aplicación se ha abierto otra vez. Tus cambios están guardados. Si estabas exportando, empieza de nuevo.",
                "The graphics card stopped responding and the application opened again. Your changes are saved. If you were exporting, start again.",
            ));
        }
        let graphics = self.found.as_ref().map(|found| &found.graphics);
        if graphics.is_some_and(|found| found.as_ref().is_none_or(|card| card.is_software)) {
            notices.push(language.pick(
                "No hay ninguna tarjeta gráfica que sirva. La imagen la dibuja el procesador: verás el vídeo a saltos y exportar tardará más. Actualizar el controlador de la tarjeta puede arreglarlo.",
                "There is no graphics card that can be used. The processor draws the picture: playback will stutter and exporting will take longer. Updating the driver of the card may fix it.",
            ));
        }
        notices
    }

    pub(crate) fn switch(&self, language: Language) -> Element<'_, Message> {
        let option = |label, is_shown| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(self.is_shown == is_shown))
                .on_press(Message::Shown(is_shown))
        };
        choices(
            row![
                option(language.pick("General", "General"), false),
                option(
                    language.pick("Espacio y diagnóstico", "Space and diagnosis"),
                    true
                ),
            ]
            .spacing(6),
        )
        .into()
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        if let Some(report) = &self.report {
            return self.report_view(report, language);
        }
        let mut content = Column::new().spacing(20);
        if let Some(notice) = self.notice_view(language) {
            content = content.push(notice);
        }
        if let Some(found) = &self.found {
            content = content
                .push(self.space_view(found, language))
                .push(calls_view(&found.calls, language));
        }
        let describe = (self.step != Step::Working).then_some(Message::Describe);
        content = content.push(
            column![
                text(language.pick("Diagnóstico", "Diagnosis")).size(14),
                note(language.pick(
                    "Reúne en un archivo lo que hace falta para buscar un fallo. Lo ves antes de guardarlo y no se envía a ningún sitio.",
                    "Gathers in one file what is needed to find a fault. You see it before saving it and nothing is sent anywhere.",
                )),
                action(language.pick("Exportar diagnóstico…", "Export diagnosis…"), describe),
            ]
            .spacing(6),
        );
        scrollable(content.padding([0, 12]).width(Fill))
            .height(Fill)
            .into()
    }

    fn notice_view(&self, language: Language) -> Option<Element<'_, Message>> {
        let words = match self.notice.as_ref()? {
            Notice::Cleaned { freed_bytes, kept } => {
                let freed = language.pick("Espacio liberado", "Space freed");
                let mut words = format!("{freed}: {}.", size_label(*freed_bytes));
                if *kept > 0 {
                    let kept_words = language.pick(
                        "Archivos que se quedan porque se están usando",
                        "Files that stay because they are being used",
                    );
                    words = format!("{words} {kept_words}: {kept}.");
                }
                words
            }
            Notice::Busy => language
                .pick(
                    "Ahora no se puede: hay otra ventana del editor abierta, una orden en marcha o una descarga. Ciérrala o espera, y repite.",
                    "Not possible now: another window of the editor, a command or a download is running. Close it or wait, and try again.",
                )
                .into(),
            Notice::Saved => language.pick("Diagnóstico guardado.", "Diagnosis saved.").into(),
            Notice::Failed(ServiceError::Invalid { reason }) if reason.contains("diagnosis") => {
                language
                    .pick(
                        "No se puede escribir en ese sitio. Elige otro.",
                        "That place is not writable. Choose another one.",
                    )
                    .into()
            }
            Notice::Failed(error) => language.error(error),
        };
        Some(text(words).size(13).into())
    }

    fn space_view<'a>(&'a self, found: &'a Found, language: Language) -> Element<'a, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let space = &found.space;
        let line = |label: &'static str, amount: String| {
            row![text(label).size(13).width(Fill), text(amount).size(13)].align_y(Center)
        };
        let limited = format!(
            "{} / {}",
            size_label(space.light_copies),
            size_label(space.light_copies_limit)
        );
        let can_empty = self.step != Step::Working && space.light_copies > 0;
        let mut content = column![
            text(pick("Espacio que ocupa", "Space it takes")).size(14),
            line(pick("Copias ligeras", "Light copies"), limited),
            note(pick(
                "Sirven para ver con fluidez los vídeos grandes. Se pueden rehacer: al pasar del límite se borran las que llevan más tiempo sin usarse.",
                "They make large videos play smoothly. They can be made again: above the limit, the ones unused for the longest time are deleted.",
            )),
            action(
                pick("Vaciar copias ligeras", "Empty light copies"),
                can_empty.then_some(Message::Empty)
            ),
            line(
                pick("Material de internet", "Web media"),
                size_label(space.web_media)
            ),
        ]
        .spacing(6);
        content = content.push(self.web_view(&found.unused, language));
        content
            .push(line(
                pick("Modelos de voz", "Speech models"),
                size_label(space.speech_models),
            ))
            .push(line(
                pick("Proyectos", "Projects"),
                size_label(space.projects),
            ))
            .push(line(pick("Registros", "Logs"), size_label(space.logs)))
            .into()
    }

    fn web_view<'a>(&self, unused: &'a [WebFileDto], language: Language) -> Element<'a, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        if unused.is_empty() {
            return note(pick(
                "Son originales: nunca se borran solos. Ahora los usan todos tus proyectos.",
                "They are originals: they are never deleted on their own. All of them are used by your projects.",
            ));
        }
        if self.step != Step::Asking {
            return column![
                note(pick(
                    "Son originales: nunca se borran solos. Hay algunos que no están en ningún proyecto.",
                    "They are originals: they are never deleted on their own. Some of them are not in any project.",
                )),
                action(
                    pick("Ver los que no se usan…", "See the unused ones…"),
                    (self.step != Step::Working).then_some(Message::AskAboutWeb(true))
                ),
            ]
            .spacing(6)
            .into();
        }
        let list = unused.iter().fold(Column::new().spacing(2), |list, file| {
            list.push(text(format!("{} ({})", file.name, size_label(file.bytes))).size(12))
        });
        column![
            text(pick(
                "¿Borrar estos archivos? No están en ningún proyecto y no se pueden recuperar.",
                "Delete these files? They are not in any project and cannot be recovered.",
            ))
            .size(13),
            list,
            row![
                action(pick("Borrarlos", "Delete them"), Some(Message::RemoveWeb)),
                action(
                    pick("No borrar nada", "Delete nothing"),
                    Some(Message::AskAboutWeb(false))
                ),
            ]
            .spacing(6),
        ]
        .spacing(6)
        .into()
    }

    fn report_view<'a>(&'a self, report: &'a str, language: Language) -> Element<'a, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let mut content = column![
            text(pick("Diagnóstico", "Diagnosis")).size(14),
            note(pick(
                "Esto es exactamente lo que se guarda. No lleva claves, textos ni nombres de tus vídeos.",
                "This is exactly what is saved. It has no keys, no texts and no names of your videos.",
            )),
        ]
        .spacing(8);
        if let Some(notice) = self.notice_view(language) {
            content = content.push(notice);
        }
        content
            .push(
                scrollable(container(text(report).size(11).font(Font::MONOSPACE)).padding([0, 12]))
                    .height(Fill),
            )
            .push(
                row![
                    button(text(pick("Guardar…", "Save…")).size(12))
                        .style(style::chosen)
                        .on_press(Message::ChooseFile),
                    action(pick("Volver", "Back"), Some(Message::CloseReport)),
                ]
                .spacing(6),
            )
            .into()
    }
}

fn calls_view(calls: &[AiCallDto], language: Language) -> Element<'_, Message> {
    let pick = |spanish, english| language.pick(spanish, english);
    let failed = calls
        .iter()
        .filter(|call| call.outcome != AiOutcomeDto::Answered)
        .count();
    let tokens: u64 = calls
        .iter()
        .flat_map(|call| [call.input_tokens, call.output_tokens])
        .flatten()
        .sum();
    let summary = format!(
        "{}: {} · {}: {failed} · tokens: {tokens}",
        pick("Llamadas recientes", "Recent calls"),
        calls.len(),
        pick("sin respuesta", "without an answer"),
    );
    let mut content = column![
        text(pick("Uso de la IA", "Use of the AI")).size(14),
        note(pick(
            "Solo se anota en este equipo, y nunca lo que se escribe ni lo que contesta.",
            "It is only noted on this computer, and never what is written or answered.",
        )),
        text(summary).size(13),
    ]
    .spacing(6);
    for call in calls.iter().take(SHOWN_CALLS) {
        content = content.push(note(call.line(language.into())));
    }
    content.into()
}

#[cfg(test)]
mod tests;
