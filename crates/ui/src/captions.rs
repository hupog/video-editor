use crate::file_names::suggested;
use crate::focus::button;
use crate::style;
use crate::texts::Language;
use crate::timeline::clock;
use contracts::{
    ClipDto, ClipKind, ImportedSubtitlesDto, Result, SubtitleFormatDto, SubtitleOutputDto,
    TICKS_PER_SECOND, TimelineCommandDto, TimelineDto, TrackType,
};
use iced::widget::{Column, column, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

const PER_PAGE: usize = 40;
const EXTENSIONS: [&str; 2] = ["srt", "vtt"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    Text,
    Start,
    End,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Shown(bool),
    PageChosen(usize),
    Typed(Uuid, Field, String),
    Accepted(Uuid),
    Do(TimelineCommandDto),
    JumpedTo(i64),
    Import,
    Chosen(Option<PathBuf>),
    Imported(Result<ImportedSubtitlesDto>),
    Export,
    SavedAs(Option<PathBuf>),
    Exported(Result<String>),
}

#[derive(Debug, Default)]
pub(crate) struct Captions {
    pub(crate) is_open: bool,
    page: Option<usize>,
    drafts: HashMap<(Uuid, Field), String>,
}

pub(crate) async fn choose_file() -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new().add_filter("SRT, VTT", &EXTENSIONS);
    dialog.pick_file().await.map(|file| file.path().to_owned())
}

pub(crate) async fn choose_output(name: String) -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new()
        .set_file_name(format!("{}.srt", suggested(&name)))
        .add_filter("SRT", &["srt"])
        .add_filter("VTT", &["vtt"]);
    dialog.save_file().await.map(|file| file.path().to_owned())
}

pub(crate) fn imported(found: &ImportedSubtitlesDto, language: Language) -> String {
    let added = language.pick("subtítulos añadidos", "captions added");
    let mut told = format!("{} {added}.", found.added);
    if found.ignored > 0 {
        let ignored = language.pick(
            "no se han usado: les falta texto, su tiempo no es válido o caen fuera del vídeo.",
            "were not used: they have no text, a wrong time or fall outside the video.",
        );
        told = format!("{told} {} {ignored}", found.ignored);
    }
    told
}

fn moment(written: &str) -> Option<i64> {
    let written = written.trim().replace(',', ".");
    let mut total = 0.0_f64;
    for part in written.split(':') {
        let is_plain = part
            .chars()
            .all(|letter| letter.is_ascii_digit() || letter == '.');
        let value: f64 = part.parse().ok().filter(|_| is_plain)?;
        total = total * 60.0 + value;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a day in ticks fits in 64 bits"
    )]
    let millis = (total <= 86_400.0).then(|| (total * 1000.0).round() as i64)?;
    Some(millis * (TICKS_PER_SECOND / 1000))
}

fn listed(timeline: &TimelineDto) -> Vec<(&ClipDto, &str)> {
    let mut found: Vec<_> = timeline
        .tracks
        .iter()
        .filter(|track| track.kind == TrackType::Caption)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| match &clip.kind {
            ClipKind::Caption { text, .. } => Some((clip, text.as_str())),
            _ => None,
        })
        .collect();
    found.sort_by_key(|(clip, _)| clip.start_ticks);
    found
}

pub(crate) fn has_any(timeline: &TimelineDto) -> bool {
    timeline
        .tracks
        .iter()
        .any(|track| track.kind == TrackType::Caption && !track.clips.is_empty())
        || timeline.nested.iter().any(|nested| {
            let mut tracks = nested.tracks.iter();
            tracks.any(|track| track.kind == TrackType::Caption && !track.clips.is_empty())
        })
}

fn small<'a>(label: &'static str, message: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::quiet)
        .on_press_maybe(message)
        .into()
}

impl Captions {
    pub(crate) fn update(&mut self, message: &Message) {
        match message {
            Message::Shown(shown) => {
                self.is_open = *shown;
                self.page = None;
            }
            Message::PageChosen(page) => self.page = Some(*page),
            Message::Typed(clip, field, written) => {
                self.drafts.insert((*clip, *field), written.clone());
            }
            _ => {}
        }
    }

    fn typed(&self, clip: &ClipDto, field: Field) -> Option<&str> {
        self.drafts.get(&(clip.id, field)).map(String::as_str)
    }

    pub(crate) fn accepted(
        &mut self,
        timeline: &TimelineDto,
        id: Uuid,
    ) -> Option<Vec<TimelineCommandDto>> {
        let (clip, _) = *listed(timeline).iter().find(|(clip, _)| clip.id == id)?;
        let end = clip.start_ticks + clip.duration_ticks;
        let time = |field, saved| match self.typed(clip, field) {
            Some(written) => moment(written),
            None => Some(saved),
        };
        let (start_ticks, end_ticks) = (
            time(Field::Start, clip.start_ticks)?,
            time(Field::End, end)?,
        );
        let mut commands = Vec::new();
        if let Some(text) = self.typed(clip, Field::Text) {
            let text = text.into();
            commands.push(TimelineCommandDto::SetText { clip: id, text });
        }
        if (start_ticks, end_ticks) != (clip.start_ticks, end) {
            commands.push(TimelineCommandDto::SetCaptionTimes {
                clip: id,
                start_ticks,
                end_ticks,
            });
        }
        self.drafts.retain(|(clip, _), _| *clip != id);
        Some(commands)
    }

    pub(crate) fn view(
        &self,
        timeline: &TimelineDto,
        playhead: i64,
        language: Language,
    ) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let found = listed(timeline);
        let bar = row![
            small(pick("Importar…", "Import…"), Some(Message::Import)),
            small(
                pick("Guardar en archivo…", "Save to a file…"),
                (!found.is_empty()).then_some(Message::Export)
            ),
        ]
        .spacing(6);
        if found.is_empty() {
            let empty = pick(
                "Todavía no hay subtítulos. Impórtalos aquí o créalos a partir de la voz.",
                "There are no captions yet. Import them here or create them from the speech.",
            );
            return column![bar, text(empty).size(13).style(style::muted)]
                .spacing(10)
                .into();
        }
        let pages = found.len().div_ceil(PER_PAGE);
        let current = found.partition_point(|(clip, _)| clip.start_ticks <= playhead);
        let page = self.page.unwrap_or(current.saturating_sub(1) / PER_PAGE);
        let page = page.min(pages - 1);
        let from = page * PER_PAGE;
        let shown = &found[from..(from + PER_PAGE).min(found.len())];
        let turning = (pages > 1).then(|| {
            let label = format!("{}–{} / {}", from + 1, from + shown.len(), found.len());
            let before = page.checked_sub(1).map(Message::PageChosen);
            let after = (page + 1 < pages).then_some(Message::PageChosen(page + 1));
            row![small("‹", before), text(label).size(12), small("›", after)]
                .spacing(8)
                .align_y(Center)
        });
        let rows = shown.iter().enumerate().map(|(index, (clip, content))| {
            let is_last = from + index + 1 == found.len();
            self.line(clip, content, (playhead, is_last), language)
        });
        let help = pick(
            "Intro guarda el cambio de un texto o de un tiempo (minutos:segundos).",
            "Enter saves the change of a text or a time (minutes:seconds).",
        );
        column![
            bar,
            text(help).size(11).style(style::muted),
            turning,
            scrollable(Column::with_children(rows).spacing(12).padding([0, 10])).height(Fill),
        ]
        .spacing(8)
        .into()
    }

    fn line<'a>(
        &self,
        clip: &ClipDto,
        content: &str,
        (playhead, is_last): (i64, bool),
        language: Language,
    ) -> Element<'a, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let id = clip.id;
        let end = clip.start_ticks + clip.duration_ticks;
        let field = |field, saved: &str| {
            let written = self.typed(clip, field).unwrap_or(saved);
            text_input("", written)
                .on_input(move |written| Message::Typed(id, field, written))
                .on_submit(Message::Accepted(id))
                .size(12)
        };
        let edited = [Field::Text, Field::Start, Field::End]
            .into_iter()
            .any(|field| self.typed(clip, field).is_some());
        let save = edited.then(|| {
            button(text(pick("Guardar", "Save")).size(12))
                .padding([4, 8])
                .style(style::chosen)
                .on_press(Message::Accepted(id))
        });
        let inside = clip.start_ticks < playhead && playhead < end;
        let split = TimelineCommandDto::SplitCaption {
            clip: id,
            at_ticks: inside.then_some(playhead),
        };
        let join = TimelineCommandDto::JoinCaption { clip: id };
        let can_split = content.split_whitespace().nth(1).is_some();
        column![
            row![
                field(Field::Start, &clock(clip.start_ticks)).width(74),
                field(Field::End, &clock(end)).width(74),
                small(pick("Ir", "Go"), Some(Message::JumpedTo(clip.start_ticks))),
            ]
            .spacing(4)
            .align_y(Center),
            field(Field::Text, content),
            row![
                save,
                small(
                    pick("Dividir", "Split"),
                    can_split.then_some(Message::Do(split))
                ),
                small(
                    pick("Unir al siguiente", "Join next"),
                    (!is_last).then_some(Message::Do(join))
                ),
            ]
            .spacing(4)
            .wrap()
            .vertical_spacing(4),
        ]
        .spacing(4)
        .into()
    }
}

pub(crate) fn outputs<'a, Sent: Clone + 'a>(
    chosen: SubtitleOutputDto,
    language: Language,
    change: impl Fn(SubtitleOutputDto) -> Sent,
) -> Element<'a, Sent> {
    let format = chosen.file().unwrap_or_default();
    let toggle = |label, active, wanted| {
        button(text(label).size(12))
            .padding([4, 10])
            .style(style::toggle(active))
            .on_press(change(wanted))
    };
    let places = [
        (
            language.pick("En el vídeo", "In the video"),
            SubtitleOutputDto::InVideo,
        ),
        (
            language.pick("En archivo aparte", "In their own file"),
            SubtitleOutputDto::Apart(format),
        ),
        (
            language.pick("En los dos", "In both"),
            SubtitleOutputDto::Both(format),
        ),
    ];
    let mut content = row![
        iced::widget::Space::new().width(Fill),
        text(language.pick("Subtítulos", "Captions")).size(12)
    ];
    for (label, wanted) in places {
        content = content.push(toggle(label, chosen == wanted, wanted));
    }
    if chosen.file().is_some() {
        for own in SubtitleFormatDto::ALL {
            let wanted = match chosen {
                SubtitleOutputDto::Both(_) => SubtitleOutputDto::Both(own),
                _ => SubtitleOutputDto::Apart(own),
            };
            let label = match own {
                SubtitleFormatDto::Srt => "SRT",
                SubtitleFormatDto::Vtt => "VTT",
            };
            content = content.push(toggle(label, own == format, wanted));
        }
    }
    content.spacing(8).align_y(Center).into()
}

#[cfg(test)]
mod tests;
