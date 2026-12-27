use crate::SharedServices;
use crate::file_names::suggested;
use crate::focus::{self, button};
use crate::style;
use crate::texts::Language;
use contracts::{ExchangeKindDto, ExchangeReportDto, ImportEditDto, Result, clip_count};
use iced::widget::{Column, column, container, row, text};
use iced::{Center, Element, Fill, Task};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const LISTED: usize = 6;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Opened,
    Send(ExchangeKindDto),
    SendTo(ExchangeKindDto, Option<PathBuf>),
    Sent(Result<ExchangeReportDto>),
    Bring,
    Chosen(Option<PathBuf>),
    AddFolder,
    FolderChosen(Option<PathBuf>),
    Checked(Result<ExchangeReportDto>),
    Import,
    Imported(Result<ExchangeReportDto>),
    Closed,
}

pub(crate) enum After {
    Nothing,
    Reload,
    Failed(contracts::ServiceError),
}

#[derive(Default)]
struct Bringing {
    edit: Option<ImportEditDto>,
    seen: Option<ExchangeReportDto>,
}

#[derive(Default)]
pub(crate) struct Exchange {
    is_open: bool,
    bringing: Bringing,
    done: Option<(bool, ExchangeReportDto)>,
}

async fn asked_output(name: String, kind: ExchangeKindDto) -> Option<PathBuf> {
    let extension = kind.extension();
    let dialog = rfd::AsyncFileDialog::new()
        .set_file_name(format!("{}.{extension}", suggested(&name)))
        .add_filter(kind.name(), &[extension]);
    dialog.save_file().await.map(|file| file.path().to_owned())
}

async fn asked_edit() -> Option<PathBuf> {
    let known = ExchangeKindDto::ALL.map(ExchangeKindDto::extension);
    let dialog = rfd::AsyncFileDialog::new().add_filter("FCPXML, EDL", &known);
    dialog.pick_file().await.map(|file| file.path().to_owned())
}

async fn asked_folder() -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new();
    dialog
        .pick_folder()
        .await
        .map(|folder| folder.path().to_owned())
}

fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl Exchange {
    pub(crate) fn update(
        &mut self,
        services: &SharedServices,
        (project, name): (Uuid, &str),
        message: Message,
    ) -> (Task<Message>, After) {
        let services = Arc::clone(services);
        let mut after = After::Nothing;
        let task = match message {
            Message::Opened => {
                *self = Self {
                    is_open: true,
                    ..Self::default()
                };
                Task::none()
            }
            Message::Closed => {
                *self = Self::default();
                Task::none()
            }
            Message::Send(kind) => {
                Task::perform(asked_output(name.to_owned(), kind), move |path| {
                    Message::SendTo(kind, path)
                })
            }
            Message::SendTo(kind, Some(path)) => Task::perform(
                async move {
                    let output = written(&path);
                    services.export_edit(project, kind, output, true).await
                },
                Message::Sent,
            ),
            Message::Bring => Task::perform(asked_edit(), Message::Chosen),
            Message::Chosen(Some(path)) => {
                let folder = path.parent().map(written);
                self.bringing.edit = Some(ImportEditDto {
                    path: written(&path),
                    folders: folder.into_iter().collect(),
                    frame_rate: None,
                });
                self.check(services, project)
            }
            Message::AddFolder => Task::perform(asked_folder(), Message::FolderChosen),
            Message::FolderChosen(Some(folder)) => {
                if let Some(edit) = &mut self.bringing.edit {
                    edit.folders.push(written(&folder));
                }
                self.check(services, project)
            }
            Message::Checked(Ok(seen)) => {
                self.done = None;
                self.bringing.seen = Some(seen);
                Task::none()
            }
            Message::Import => {
                let edit = self.bringing.edit.take();
                self.bringing.seen = None;
                edit.map_or_else(Task::none, |edit| {
                    Task::perform(
                        async move { services.import_edit(project, edit).await },
                        Message::Imported,
                    )
                })
            }
            Message::Sent(Ok(report)) => {
                self.done = Some((true, report));
                Task::none()
            }
            Message::Imported(Ok(report)) => {
                self.done = Some((false, report));
                after = After::Reload;
                Task::none()
            }
            Message::Sent(Err(error))
            | Message::Checked(Err(error))
            | Message::Imported(Err(error)) => {
                after = After::Failed(error);
                Task::none()
            }
            Message::SendTo(_, None) | Message::Chosen(None) | Message::FolderChosen(None) => {
                Task::none()
            }
        };
        (task, after)
    }

    fn check(&self, services: SharedServices, project: Uuid) -> Task<Message> {
        let edit = self.bringing.edit.clone();
        edit.map_or_else(Task::none, |edit| {
            Task::perform(
                async move { services.check_edit(project, edit).await },
                Message::Checked,
            )
        })
    }

    pub(crate) fn view<'a>(&self, language: Language) -> Option<Element<'a, Message>> {
        if !self.is_open {
            return None;
        }
        let press = |label, message| {
            Element::from(
                button(text(label).size(12))
                    .padding([4, 10])
                    .style(style::quiet)
                    .on_press(message),
            )
        };
        let title = language.pick(
            "DaVinci Resolve, Final Cut y Premiere",
            "DaVinci Resolve, Final Cut and Premiere",
        );
        let top = row![
            text(title).size(13).width(Fill),
            press(
                language.pick("Traer un montaje…", "Bring an edit…"),
                Message::Bring
            ),
            press(
                language.pick("Guardar FCPXML…", "Save FCPXML…"),
                Message::Send(ExchangeKindDto::Fcpxml)
            ),
            press(
                language.pick("Guardar EDL…", "Save EDL…"),
                Message::Send(ExchangeKindDto::Edl)
            ),
            press("✕", Message::Closed),
        ]
        .spacing(8)
        .align_y(Center);
        let seen = self.bringing.seen.as_ref().map(|seen| {
            let actions = row![
                press(
                    language.pick("Buscar en otra carpeta…", "Look in another folder…"),
                    Message::AddFolder
                ),
                button(text(language.pick("Traer al montaje", "Bring into the edit")).size(12))
                    .style(style::chosen)
                    .on_press(Message::Import),
            ];
            column![told(seen, None, language), actions.spacing(8)].spacing(6)
        });
        let done = self.done.as_ref();
        let done = done.map(|(sent, report)| told(report, Some(*sent), language));
        Some(
            container(column![top, seen, done].spacing(8))
                .id(focus::DIALOG)
                .padding([6, 10])
                .style(style::panel)
                .into(),
        )
    }
}

fn told<'a>(
    report: &ExchangeReportDto,
    sent: Option<bool>,
    language: Language,
) -> Element<'a, Message> {
    let head = match sent {
        Some(true) => {
            let label = language.pick("Guardado en", "Saved to");
            format!("{label} {} ({})", report.path, clip_count(report.clips))
        }
        Some(false) => {
            let label = language.pick("Montaje añadido", "Edit added");
            format!("{label}: {} ({})", report.name, clip_count(report.clips))
        }
        None => format!("{} ({})", report.name, clip_count(report.clips)),
    };
    let lost: Vec<_> = report
        .media
        .iter()
        .filter(|media| !media.found)
        .map(|media| media.name.as_str())
        .collect();
    let missing = (!lost.is_empty()).then(|| {
        let label = language.pick("No se encuentran", "Not found");
        let more = lost.len().saturating_sub(LISTED);
        let named = lost[..lost.len().min(LISTED)].join(", ");
        let more = if more > 0 {
            format!(" (+{more})")
        } else {
            String::new()
        };
        format!("{label}: {named}{more}")
    });
    let lines = missing.into_iter().chain(
        report
            .losses
            .iter()
            .map(|loss| loss.explained(language.into())),
    );
    lines
        .fold(
            Column::new().spacing(4).push(text(head).size(12)),
            |list, line| list.push(text(format!("· {line}")).size(12).style(text::warning)),
        )
        .into()
}
