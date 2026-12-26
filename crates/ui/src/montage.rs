use crate::editor;
use crate::focus::{button, choices, slider};
use crate::source::Mark;
use crate::style;
use crate::texts::Language;
use crate::timeline::clock;
use contracts::{
    AttributeGroup, ClipDto, Curve, LimitDto, MarkerDto, MomentDto, MontageDto, RatePointDto,
    Result, ServiceError, TICKS_PER_SECOND, TimelineDto, TintDto, VersionDto,
};
use iced::widget::{Column, Row, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};
use std::collections::HashSet;
use uuid::Uuid;

pub(crate) const FREEZE_TICKS: i64 = 2 * TICKS_PER_SECOND;
const RATES: std::ops::RangeInclusive<f32> = 10.0..=400.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Paste,
    Clear,
    Markers,
    Versions,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Marked(Mark),
    PanelChosen(Option<Panel>),
    GroupToggled(AttributeGroup),
    AttributesAccepted,
    VersionsLoaded(Result<Vec<VersionDto>>),
    VersionTyped(String),
    VersionSaved(Result<VersionDto>),
    VersionForgotten(Uuid, Result<()>),
    SaveVersion,
    OpenVersion(Uuid),
    ForgetVersion(Uuid),
    MarkerChosen(Uuid),
    MarkerNamed(String),
    MarkerNoted(String),
    MarkerTinted(Option<TintDto>),
    MarkerAccepted,
    NameTyped(Uuid, String),
    LengthTyped(Uuid, String),
    TextAccepted,
    RateMoved(Uuid, i64, f32),
    RateAccepted,
    SplitScenes(Uuid),
    FindSource(Uuid),
    SourceFound(Result<MomentDto>),
    FindUse,
    UsesFound(Result<Vec<MomentDto>>),
    Replace(Uuid),
    ClearMarked(bool),
    LimitToClips,
    LimitToMarks,
    LimitCleared,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    marker: Uuid,
    label: String,
    note: String,
}

#[derive(Clone, Copy)]
pub(crate) enum Repaint {
    Keep,
    With(Option<TintDto>),
}

#[derive(Default)]
pub(crate) struct Montage {
    pub(crate) start: Option<i64>,
    pub(crate) end: Option<i64>,
    pub(crate) panel: Option<Panel>,
    pub(crate) groups: HashSet<AttributeGroup>,
    pub(crate) limit: Option<LimitDto>,
    pub(crate) versions: Vec<VersionDto>,
    pub(crate) version_name: String,
    written: Option<Written>,
    name: Option<(Uuid, String)>,
    length: Option<(Uuid, String)>,
    rate: Option<(Uuid, i64, f32)>,
}

pub(crate) struct Placed {
    pub(crate) source_start: i64,
    pub(crate) length: i64,
    pub(crate) at: i64,
}

pub(crate) fn three_points(
    (source_in, source_out, duration): (Option<i64>, Option<i64>, i64),
    (start, end): (Option<i64>, Option<i64>),
    playhead: i64,
) -> Placed {
    let from = source_in.unwrap_or(0);
    let own = source_out.unwrap_or(duration) - from;
    let Some((start, end)) = start.zip(end) else {
        let at = match (start, end) {
            (Some(start), _) => start,
            (None, Some(end)) => (end - own).max(0),
            (None, None) => playhead,
        };
        return Placed {
            source_start: from,
            length: own,
            at,
        };
    };
    let wanted = end - start;
    let source_start = match (source_in, source_out) {
        (None, Some(out)) => (out - wanted).max(0),
        _ => from,
    };
    Placed {
        source_start,
        length: wanted.min(duration - source_start),
        at: start,
    }
}

const fn tint_color(tint: TintDto) -> [u8; 3] {
    match tint {
        TintDto::Red => [224, 72, 84],
        TintDto::Orange => [230, 126, 48],
        TintDto::Yellow => [214, 178, 40],
        TintDto::Green => [76, 168, 92],
        TintDto::Teal => [40, 160, 164],
        TintDto::Blue => [66, 128, 224],
        TintDto::Purple => [146, 98, 220],
        TintDto::Pink => [214, 92, 164],
    }
}

pub(crate) fn painted(tint: TintDto) -> iced::Color {
    let [red, green, blue] = tint_color(tint);
    iced::Color::from_rgb8(red, green, blue)
}

const fn tint_name(tint: TintDto, language: Language) -> &'static str {
    match tint {
        TintDto::Red => language.pick("Rojo", "Red"),
        TintDto::Orange => language.pick("Naranja", "Orange"),
        TintDto::Yellow => language.pick("Amarillo", "Yellow"),
        TintDto::Green => language.pick("Verde", "Green"),
        TintDto::Teal => language.pick("Turquesa", "Teal"),
        TintDto::Blue => language.pick("Azul", "Blue"),
        TintDto::Purple => language.pick("Morado", "Purple"),
        TintDto::Pink => language.pick("Rosa", "Pink"),
    }
}

const fn group_name(group: AttributeGroup, language: Language) -> &'static str {
    match group {
        AttributeGroup::Picture => language.pick("Imagen", "Picture"),
        AttributeGroup::Color => language.pick("Color", "Color"),
        AttributeGroup::Mask => language.pick("Máscara", "Mask"),
        AttributeGroup::Sound => language.pick("Sonido", "Sound"),
        AttributeGroup::Speed => language.pick("Velocidad", "Speed"),
        AttributeGroup::Transition => language.pick("Transición", "Transition"),
        AttributeGroup::Effects => language.pick("Efectos", "Effects"),
        AttributeGroup::Design => language.pick("Diseño del texto", "Text design"),
        AttributeGroup::Steady => language.pick("Estabilización", "Stabilisation"),
    }
}

fn press<'a, M: Clone + 'a>(label: &'a str, message: Option<M>) -> Element<'a, M> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::quiet)
        .on_press_maybe(message)
        .into()
}

fn switch<'a, M: Clone + 'a>(label: &'a str, active: bool, message: M) -> Element<'a, M> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

fn title<'a, M: 'a>(label: &'a str) -> Element<'a, M> {
    text(label).size(13).into()
}

fn hint<'a, M: 'a>(label: &'a str) -> Element<'a, M> {
    text(label).size(11).style(style::muted).width(Fill).into()
}

fn tints<'a, M: Clone + 'a>(
    chosen: Option<TintDto>,
    language: Language,
    message: impl Fn(Option<TintDto>) -> M,
) -> Element<'a, M> {
    let none = switch(
        language.pick("Sin color", "No color"),
        chosen.is_none(),
        message(None),
    );
    let row = TintDto::ALL
        .into_iter()
        .fold(row![none].spacing(4), |row, tint| {
            let label = if chosen == Some(tint) {
                format!("✓ {}", tint_name(tint, language))
            } else {
                tint_name(tint, language).into()
            };
            row.push(
                button(text(label).size(11))
                    .padding([3, 7])
                    .style(move |_, _| style::swatch(tint_color(tint)))
                    .on_press(message(Some(tint))),
            )
        });
    choices(row.wrap().vertical_spacing(4)).into()
}

fn seconds_of(written: &str) -> Option<i64> {
    let value: f64 = written.trim().replace(',', ".").parse().ok()?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the value is at most one day"
    )]
    (value > 0.0 && value < 86_400.0).then(|| (value * TICKS_PER_SECOND as f64).round() as i64)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "media lengths stay far below the limit"
)]
fn shown_seconds(ticks: i64) -> String {
    format!("{:.2}", ticks as f64 / TICKS_PER_SECOND as f64)
}

impl Montage {
    pub(crate) fn mark(&mut self, mark: Mark, playhead: i64) {
        match mark {
            Mark::In => {
                self.start = Some(playhead);
                self.end = self.end.filter(|end| *end > playhead);
            }
            Mark::Out => {
                self.end = Some(playhead).filter(|end| *end > 0);
                self.start = self.start.filter(|start| *start < playhead);
            }
            Mark::Clear => (self.start, self.end) = (None, None),
        }
    }

    pub(crate) fn range(&self) -> Option<(i64, i64)> {
        self.start.zip(self.end)
    }

    pub(crate) fn update(&mut self, message: Message) {
        match message {
            Message::PanelChosen(panel) => {
                self.written = None;
                if matches!(panel, Some(Panel::Paste | Panel::Clear)) {
                    self.groups = AttributeGroup::ALL.into_iter().collect();
                    self.groups.remove(&AttributeGroup::Speed);
                }
                self.panel = panel;
            }
            Message::GroupToggled(group) => {
                if !self.groups.remove(&group) {
                    self.groups.insert(group);
                }
            }
            Message::VersionsLoaded(Ok(versions)) => self.versions = versions,
            Message::VersionTyped(name) => self.version_name = name,
            Message::VersionSaved(Ok(version)) => {
                self.version_name.clear();
                self.versions.insert(0, version);
            }
            Message::VersionForgotten(id, Ok(())) => {
                self.versions.retain(|version| version.id != id);
            }
            Message::MarkerNamed(label) => {
                if let Some(written) = &mut self.written {
                    written.label = label;
                }
            }
            Message::MarkerNoted(note) => {
                if let Some(written) = &mut self.written {
                    written.note = note;
                }
            }
            Message::NameTyped(clip, name) => self.name = Some((clip, name)),
            Message::LengthTyped(clip, length) => self.length = Some((clip, length)),
            Message::RateMoved(clip, at, percent) => self.rate = Some((clip, at, percent)),
            Message::LimitCleared => self.limit = None,
            _ => {}
        }
    }

    pub(crate) fn write_marker(&mut self, marker: &MarkerDto) {
        self.panel = Some(Panel::Markers);
        self.written = Some(Written {
            marker: marker.id,
            label: marker.label.clone(),
            note: marker.note.clone(),
        });
    }

    pub(crate) fn marker_edit(
        &self,
        timeline: &TimelineDto,
        repaint: Repaint,
    ) -> Option<MontageDto> {
        let written = self.written.as_ref()?;
        let marker = timeline
            .markers
            .iter()
            .find(|marker| marker.id == written.marker)?;
        Some(MontageDto::SetMarker {
            marker: marker.id,
            at_ticks: marker.at_ticks,
            label: written.label.clone(),
            note: written.note.clone(),
            tint: match repaint {
                Repaint::Keep => marker.tint,
                Repaint::With(tint) => tint,
            },
        })
    }

    pub(crate) fn accept_text(&mut self) -> Option<MontageDto> {
        if let Some((clip, name)) = self.name.take() {
            return Some(MontageDto::Rename { clip, name });
        }
        let (clip, length) = self.length.take()?;
        Some(MontageDto::FitDuration {
            clip,
            duration_ticks: seconds_of(&length)?,
        })
    }

    pub(crate) fn accept_rate(&mut self, clip: &ClipDto) -> Option<MontageDto> {
        let (_, at_ticks, percent) = self.rate.take().filter(|(own, ..)| *own == clip.id)?;
        let known = clip
            .details
            .ramp
            .iter()
            .find(|point| point.at_ticks == at_ticks)?;
        Some(MontageDto::SetRatePoint {
            clip: clip.id,
            point: RatePointDto { percent, ..*known },
        })
    }

    pub(crate) fn speed<'a>(
        &'a self,
        clip: &'a ClipDto,
        playhead: i64,
        language: Language,
        has: impl Fn(&str) -> bool,
    ) -> Vec<Element<'a, editor::Message>> {
        let details = &clip.details;
        if details.still {
            return vec![hint(language.pick(
                "Imagen congelada: estira o recorta el clip para cambiar cuánto dura.",
                "Frozen picture: stretch or trim the clip to change how long it lasts.",
            ))];
        }
        let edit = |edit: MontageDto| editor::Message::Edit(edit.into());
        let backwards = has("speed.backwards").then(|| {
            switch(
                language.pick("Al revés", "Backwards"),
                details.backward,
                edit(MontageDto::SetBackward {
                    clip: clip.id,
                    backward: !details.backward,
                }),
            )
        });
        let pitch = has("speed.keep-pitch").then(|| {
            switch(
                language.pick("Conservar el tono de voz", "Keep the pitch"),
                details.keep_pitch,
                edit(MontageDto::KeepPitch {
                    clip: clip.id,
                    keep: !details.keep_pitch,
                }),
            )
        });
        let switches: Vec<_> = backwards.into_iter().chain(pitch).collect();
        let switches = (!switches.is_empty()).then(|| {
            let line = Row::with_children(switches).spacing(6);
            line.wrap().vertical_spacing(4).into()
        });
        let fit = has("speed.fit").then(|| self.fit(clip, language));
        let ramp = has("speed.ramp").then(|| self.ramp(clip, playhead, language));
        switches.into_iter().chain(fit).chain(ramp).collect()
    }

    fn fit<'a>(&'a self, clip: &'a ClipDto, language: Language) -> Element<'a, editor::Message> {
        let id = clip.id;
        let written = self
            .length
            .as_ref()
            .filter(|(own, _)| *own == id)
            .map_or_else(
                || shown_seconds(clip.duration_ticks),
                |(_, written)| written.clone(),
            );
        row![
            text(language.pick("Que dure (s)", "Make it last (s)"))
                .size(12)
                .width(110),
            text_input("", &written)
                .on_input(move |value| editor::Message::Montage(Message::LengthTyped(id, value)))
                .on_submit(editor::Message::Montage(Message::TextAccepted))
                .size(12)
                .width(80),
        ]
        .spacing(6)
        .align_y(Center)
        .into()
    }

    fn ramp<'a>(
        &'a self,
        clip: &'a ClipDto,
        playhead: i64,
        language: Language,
    ) -> Element<'a, editor::Message> {
        let edit = |edit: MontageDto| editor::Message::Edit(edit.into());
        let at_ticks = playhead - clip.start_ticks;
        let inside = (0..=clip.duration_ticks).contains(&at_ticks);
        let add = MontageDto::SetRatePoint {
            clip: clip.id,
            point: RatePointDto {
                at_ticks,
                percent: 100.0,
                curve: Curve::Smooth,
            },
        };
        let point = |part: i64, percent| RatePointDto {
            at_ticks: clip.duration_ticks * part / 4,
            percent,
            curve: Curve::Smooth,
        };
        let preset = |points: Vec<RatePointDto>| {
            edit(MontageDto::SetRamp {
                clip: clip.id,
                points,
            })
        };
        let buttons = row![
            press(
                language.pick("+ Punto en el cursor", "+ Point at the playhead"),
                inside.then(|| edit(add)),
            ),
            press(
                language.pick("Frenar en el centro", "Slow in the middle"),
                Some(preset(vec![
                    point(0, 200.0),
                    point(1, 200.0),
                    point(2, 40.0),
                    point(3, 200.0),
                ])),
            ),
            press(
                language.pick("Acelerar", "Speed up"),
                Some(preset(vec![point(0, 60.0), point(4, 300.0)])),
            ),
        ]
        .spacing(4)
        .wrap()
        .vertical_spacing(4);
        let mut content = column![
            title(language.pick("Velocidad variable", "Speed ramp")),
            buttons
        ]
        .spacing(6);
        for known in &clip.details.ramp {
            content = content.push(self.rate_row(clip, known, language));
        }
        if !clip.details.ramp.is_empty() {
            content = content.push(press(
                language.pick("Quitar la velocidad variable", "Remove the speed ramp"),
                Some(preset(Vec::new())),
            ));
        }
        content.into()
    }

    fn rate_row<'a>(
        &'a self,
        clip: &'a ClipDto,
        point: &RatePointDto,
        language: Language,
    ) -> Element<'a, editor::Message> {
        let (id, at) = (clip.id, point.at_ticks);
        let percent = self
            .rate
            .filter(|(own, moment, _)| *own == id && *moment == at)
            .map_or(point.percent, |(.., percent)| percent);
        let curve = |label, curve| {
            switch(
                label,
                point.curve == curve,
                editor::Message::Edit(
                    MontageDto::SetRatePoint {
                        clip: id,
                        point: RatePointDto { curve, ..*point },
                    }
                    .into(),
                ),
            )
        };
        let jump = clip.start_ticks + at;
        column![
            row![
                button(text(clock(jump)).size(11))
                    .padding([3, 6])
                    .style(style::quiet)
                    .on_press(editor::Message::JumpedTo(jump)),
                slider(RATES, percent, move |value| {
                    editor::Message::Montage(Message::RateMoved(id, at, value))
                })
                .step(1.0_f32)
                .on_release(editor::Message::Montage(Message::RateAccepted)),
                text(format!("{percent:.0} %")).size(11).width(44),
                press(
                    "✕",
                    Some(editor::Message::Edit(
                        MontageDto::RemoveRatePoint {
                            clip: id,
                            at_ticks: at,
                        }
                        .into(),
                    )),
                ),
            ]
            .spacing(4)
            .align_y(Center),
            choices(
                row![
                    curve(language.pick("Suave", "Smooth"), Curve::Smooth),
                    curve(language.pick("Lineal", "Linear"), Curve::Linear),
                    curve(language.pick("Salto", "Jump"), Curve::Hold),
                    curve(language.pick("Entrada", "Ease in"), Curve::EaseIn),
                    curve(language.pick("Salida", "Ease out"), Curve::EaseOut),
                ]
                .spacing(4)
            ),
        ]
        .spacing(4)
        .into()
    }

    pub(crate) fn label<'a>(
        &'a self,
        clip: &'a ClipDto,
        language: Language,
        has: impl Fn(&str) -> bool,
    ) -> Vec<Element<'a, editor::Message>> {
        let id = clip.id;
        let name = has("clip.name").then(|| {
            let known = clip.details.name.as_deref().unwrap_or_default();
            let written = self
                .name
                .as_ref()
                .filter(|(own, _)| *own == id)
                .map_or(known, |(_, written)| written.as_str());
            text_input(language.pick("Nombre propio", "Own name"), written)
                .on_input(move |value| editor::Message::Montage(Message::NameTyped(id, value)))
                .on_submit(editor::Message::Montage(Message::TextAccepted))
                .size(12)
                .into()
        });
        let tint = has("clip.tint").then(|| {
            tints(clip.details.tint, language, move |tint| {
                editor::Message::Edit(
                    MontageDto::Tint {
                        clips: vec![id],
                        tint,
                    }
                    .into(),
                )
            })
        });
        let own: Vec<_> = name.into_iter().chain(tint).collect();
        if own.is_empty() {
            return own;
        }
        let heading = title(language.pick("Nombre y color del clip", "Clip name and color"));
        std::iter::once(heading).chain(own).collect()
    }

    pub(crate) fn view<'a>(
        &'a self,
        panel: Panel,
        timeline: Option<&'a TimelineDto>,
        chosen: usize,
        language: Language,
    ) -> Element<'a, Message> {
        let content = match panel {
            Panel::Paste | Panel::Clear => self.attributes(panel, chosen, language),
            Panel::Markers => self.markers(timeline, language),
            Panel::Versions => self.saved(timeline, language),
        };
        let close = press(
            language.pick("Cerrar", "Close"),
            Some(Message::PanelChosen(None)),
        );
        container(column![content, close].spacing(10).padding(12))
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn attributes(&self, panel: Panel, chosen: usize, language: Language) -> Element<'_, Message> {
        let (label, action) = if panel == Panel::Paste {
            (
                language.pick("Pegar ajustes", "Paste settings"),
                language.pick("Pegar en los clips elegidos", "Paste on the chosen clips"),
            )
        } else {
            (
                language.pick("Quitar ajustes", "Remove settings"),
                language.pick(
                    "Quitar de los clips elegidos",
                    "Remove from the chosen clips",
                ),
            )
        };
        let groups =
            AttributeGroup::ALL
                .into_iter()
                .fold(Column::new().spacing(6), |list, group| {
                    list.push(switch(
                        group_name(group, language),
                        self.groups.contains(&group),
                        Message::GroupToggled(group),
                    ))
                });
        let ready = chosen > 0 && !self.groups.is_empty();
        column![
            title(label),
            hint(language.pick(
                "Elige qué ajustes y en qué clips. Puedes elegir varios clips en la línea de tiempo.",
                "Choose which settings and which clips. You can choose several clips in the timeline.",
            )),
            groups,
            press(action, ready.then_some(Message::AttributesAccepted)),
        ]
        .spacing(10)
        .into()
    }

    fn markers<'a>(
        &'a self,
        timeline: Option<&'a TimelineDto>,
        language: Language,
    ) -> Element<'a, Message> {
        let mut list = Column::new().spacing(8);
        for marker in timeline.into_iter().flat_map(|timeline| &timeline.markers) {
            let written = self
                .written
                .as_ref()
                .filter(|written| written.marker == marker.id);
            let label = if marker.label.is_empty() {
                language.pick("Sin nombre", "No name")
            } else {
                marker.label.as_str()
            };
            let heading = format!("{}  {label}", clock(marker.at_ticks));
            let entry = button(text(heading).size(12))
                .width(Fill)
                .padding([4, 8])
                .style(style::toggle(written.is_some()))
                .on_press(Message::MarkerChosen(marker.id));
            let note = (written.is_none() && !marker.note.is_empty())
                .then(|| text(&marker.note).size(11).style(style::muted));
            list = list.push(column![entry, note].spacing(2));
            if let Some(written) = written {
                list = list.push(
                    column![
                        text_input(language.pick("Nombre", "Name"), &written.label)
                            .on_input(Message::MarkerNamed)
                            .on_submit(Message::MarkerAccepted)
                            .size(12),
                        text_input(language.pick("Nota", "Note"), &written.note)
                            .on_input(Message::MarkerNoted)
                            .on_submit(Message::MarkerAccepted)
                            .size(12),
                        tints(marker.tint, language, Message::MarkerTinted),
                        press(
                            language.pick("Guardar", "Save"),
                            Some(Message::MarkerAccepted)
                        ),
                    ]
                    .spacing(6),
                );
            }
        }
        let empty = timeline.is_none_or(|timeline| timeline.markers.is_empty());
        column![
            title(language.pick("Marcadores", "Markers")),
            empty.then(|| hint(language.pick(
                "Pulsa M para dejar un marcador en el cursor.",
                "Press M to leave a marker at the playhead.",
            ))),
            scrollable(list).height(Fill),
        ]
        .spacing(10)
        .height(Fill)
        .into()
    }

    fn saved<'a>(
        &'a self,
        timeline: Option<&'a TimelineDto>,
        language: Language,
    ) -> Element<'a, Message> {
        let ready = !self.version_name.trim().is_empty();
        let mut list = Column::new().spacing(8);
        for version in &self.versions {
            let clips = language.pick("clips", "clips");
            let facts = format!(
                "{} · {} {clips}",
                clock(version.duration_ticks),
                version.clips
            );
            list = list.push(
                column![
                    text(&version.name).size(13),
                    text(facts).size(11).style(style::muted),
                    row![
                        press(
                            language.pick("Abrir", "Open"),
                            Some(Message::OpenVersion(version.id))
                        ),
                        press(
                            language.pick("Borrar", "Delete"),
                            Some(Message::ForgetVersion(version.id))
                        ),
                    ]
                    .spacing(4),
                ]
                .spacing(2),
            );
        }
        let now = timeline.map(|timeline| {
            let label = language.pick("Montaje actual", "Present edit");
            text(format!("{label}: {}", clock(timeline.duration_ticks))).size(12)
        });
        column![
            title(language.pick("Versiones del montaje", "Versions of the edit")),
            hint(language.pick(
                "Abrir una versión es un paso más: con Deshacer vuelves a lo que tenías.",
                "Opening a version is one more step: Undo brings back what you had.",
            )),
            now,
            text_input(
                language.pick("Nombre de esta versión", "Name of this version"),
                &self.version_name
            )
            .on_input(Message::VersionTyped)
            .on_submit_maybe(ready.then_some(Message::SaveVersion))
            .size(12),
            press(
                language.pick("Guardar esta versión", "Save this version"),
                ready.then_some(Message::SaveVersion)
            ),
            scrollable(list).height(Fill),
        ]
        .spacing(10)
        .height(Fill)
        .into()
    }

    pub(crate) fn limits(
        &self,
        language: Language,
        has: impl Fn(&str) -> bool,
    ) -> Element<'_, Message> {
        let state = match &self.limit {
            None => None,
            Some(LimitDto::Clips(clips)) if clips.len() == 1 => Some(
                language
                    .pick(
                        "Solo cambiará el clip elegido",
                        "Only the chosen clip will change",
                    )
                    .to_owned(),
            ),
            Some(LimitDto::Clips(clips)) => Some(format!(
                "{} ({})",
                language.pick(
                    "Solo cambiarán los clips elegidos",
                    "Only the chosen clips will change"
                ),
                clips.len()
            )),
            Some(LimitDto::Range {
                start_ticks,
                end_ticks,
            }) => Some(format!(
                "{} {}–{}",
                language.pick("Solo cambiará", "Only this will change:"),
                clock(*start_ticks),
                clock(*end_ticks)
            )),
        };
        let offered =
            self.limit.is_none() && self.range().is_some() && has("timeline.limit-change");
        column![
            state.map(|state| {
                row![
                    text(state).size(12).width(Fill),
                    press(
                        language.pick("Todo el montaje", "The whole edit"),
                        Some(Message::LimitCleared)
                    ),
                ]
                .spacing(6)
                .align_y(Center)
            }),
            offered.then(|| press(
                language.pick(
                    "Cambiar solo entre las marcas",
                    "Change only between the marks"
                ),
                Some(Message::LimitToMarks)
            )),
        ]
        .spacing(4)
        .into()
    }

    pub(crate) fn bar(
        &self,
        language: Language,
        has: impl Fn(&str) -> bool,
    ) -> Element<'_, Message> {
        let markers = has("timeline.marker-list").then(|| {
            press(
                language.pick("Marcadores", "Markers"),
                Some(Message::PanelChosen(Some(Panel::Markers))),
            )
        });
        let versions = has("timeline.versions").then(|| {
            press(
                language.pick("Versiones", "Versions"),
                Some(Message::PanelChosen(Some(Panel::Versions))),
            )
        });
        let range = self.range();
        let moments = range.map(|(start, end)| {
            text(format!("{}–{}", clock(start), clock(end)))
                .size(12)
                .style(style::muted)
        });
        let lift = range.filter(|_| has("edit.lift")).map(|_| {
            press(
                language.pick("Levantar", "Lift"),
                Some(Message::ClearMarked(false)),
            )
        });
        let extract = range.filter(|_| has("edit.extract")).map(|_| {
            press(
                language.pick("Extraer", "Extract"),
                Some(Message::ClearMarked(true)),
            )
        });
        let marked = self.start.is_some() || self.end.is_some();
        let clear = marked.then(|| {
            press(
                language.pick("Quitar marcas", "Clear marks"),
                Some(Message::Marked(Mark::Clear)),
            )
        });
        row![markers, versions, moments, lift, extract, clear]
            .spacing(4)
            .align_y(Center)
            .into()
    }
}

pub(crate) const fn failure(message: &Message) -> Option<&ServiceError> {
    match message {
        Message::VersionsLoaded(Err(error))
        | Message::VersionSaved(Err(error))
        | Message::VersionForgotten(_, Err(error))
        | Message::SourceFound(Err(error))
        | Message::UsesFound(Err(error)) => Some(error),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(
        source: (Option<i64>, Option<i64>),
        timeline: (Option<i64>, Option<i64>),
    ) -> (i64, i64, i64) {
        let placed = three_points((source.0, source.1, 100), timeline, 7);
        (placed.source_start, placed.length, placed.at)
    }

    #[test]
    fn any_three_marks_decide_the_fourth() {
        assert_eq!(placed((None, None), (None, None)), (0, 100, 7));
        assert_eq!(placed((Some(20), Some(50)), (None, None)), (20, 30, 7));
        assert_eq!(placed((Some(20), Some(50)), (Some(40), None)), (20, 30, 40));
        assert_eq!(placed((Some(20), Some(50)), (None, Some(90))), (20, 30, 60));
        assert_eq!(placed((Some(20), None), (Some(40), Some(55))), (20, 15, 40));
        assert_eq!(placed((None, Some(50)), (Some(40), Some(55))), (35, 15, 40));
        assert_eq!(placed((Some(90), None), (Some(0), Some(55))), (90, 10, 0));
        assert_eq!(placed((None, Some(5)), (Some(0), Some(55))), (0, 55, 0));
    }

    #[test]
    fn marks_never_cross_each_other() {
        let mut montage = Montage::default();
        montage.mark(Mark::Out, 0);
        assert_eq!(montage.end, None);
        montage.mark(Mark::In, 30);
        montage.mark(Mark::Out, 60);
        assert_eq!(montage.range(), Some((30, 60)));
        montage.mark(Mark::In, 70);
        assert_eq!((montage.start, montage.end), (Some(70), None));
        montage.mark(Mark::Clear, 0);
        assert_eq!(montage.start, None);
    }

    #[test]
    fn a_length_is_read_with_comma_or_point() {
        assert_eq!(seconds_of("1,5"), Some(TICKS_PER_SECOND * 3 / 2));
        assert_eq!(seconds_of(" 2.0 "), Some(2 * TICKS_PER_SECOND));
        for wrong in ["", "0", "-1", "abc", "NaN", "999999"] {
            assert_eq!(seconds_of(wrong), None);
        }
    }
}
