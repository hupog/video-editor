mod montage;
mod titles;

use crate::editor::Message;
use crate::focus::{self, button};
use crate::keys::{Keys, Shortcut};
use crate::style;
use crate::texts::Language;
use crate::timeline::{Spot, Switch};
use crate::toolbox::{self, Visible};
use contracts::{
    ClipDto, ClipEdge, ClipKind, FormatDto, PlaceMode, TICKS_PER_SECOND, TimelineCommandDto,
    TimelineDto, TrackDto, TrackType, TransitionDto, TransitionStyle, TrimStyle, is_in_use,
};
use iced::widget::{
    Column, container, mouse_area, opaque, pin, row, rule, scrollable, space, stack, text,
};
use iced::{Element, Fill, Point, Size};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const WIDTH: f32 = 290.0;
const ROW: f32 = 27.0;
const SEPARATOR: f32 = 9.0;
const PADDING: f32 = 5.0;
const MARGIN: f32 = 4.0;

#[derive(Clone, Debug)]
pub(crate) enum Choice {
    Edit(Vec<TimelineCommandDto>),
    Copy,
    Cut,
    Paste { at: i64, mode: PlaceMode },
    Duplicate,
    Title(i64),
    SelectFrom(i64),
    Toggle(Uuid, Switch),
    Open(Uuid),
    Do(Shortcut),
    Brand(bool),
    More(Spot),
    CutOnBeat,
    FindPauses,
    Export,
    TrackEffects(Uuid),
    Montage(crate::montage::Message),
    ExportMore,
    Canvas,
    Exchange,
    Captions,
    ImportSubtitles,
    Sticker(i64),
}

pub(crate) type Actions = HashMap<&'static str, Vec<(&'static str, Option<Choice>)>>;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Menu {
    pub(crate) spot: Spot,
    pub(crate) at: Point,
}

#[derive(Clone, Debug)]
enum Entry {
    Item {
        option: &'static str,
        label: &'static str,
        keys: String,
        choice: Option<Choice>,
    },
    Separator,
}

pub(crate) struct Context<'a> {
    pub(crate) timeline: &'a TimelineDto,
    pub(crate) selection: &'a HashSet<Uuid>,
    pub(crate) can_paste: bool,
    pub(crate) has_brand: bool,
    pub(crate) has_source: bool,
    pub(crate) marked: Option<(i64, i64)>,
    pub(crate) keys: &'a Keys,
    pub(crate) visible: &'a Visible,
    pub(crate) language: Language,
}

impl Menu {
    pub(crate) fn over<'a>(
        self,
        page: Element<'a, Message>,
        context: &Context<'_>,
        window: Size,
    ) -> Element<'a, Message> {
        let entries = context.shown(self.spot);
        let height = entries.iter().map(Entry::height).sum::<f32>() + 2.0 * PADDING;
        let height = height.min(window.height - 2.0 * MARGIN);
        let x = self.at.x.min(window.width - WIDTH - MARGIN).max(0.0);
        let y = self.at.y.min(window.height - height - MARGIN).max(0.0);
        let list = entries
            .into_iter()
            .fold(Column::new(), |list, entry| list.push(entry.view()));
        let panel = container(scrollable(list))
            .id(focus::MENU)
            .width(WIDTH)
            .height(height)
            .padding(PADDING)
            .style(style::menu);
        let outside = mouse_area(space().width(Fill).height(Fill))
            .on_press(Message::MenuClosed)
            .on_right_press(Message::MenuClosed);
        stack![page, opaque(outside), pin(opaque(panel)).x(x).y(y)].into()
    }
}

impl Entry {
    fn of(self, id: &'static str) -> Self {
        match self {
            Self::Item {
                label,
                keys,
                choice,
                ..
            } => Self::Item {
                option: id,
                label,
                keys,
                choice,
            },
            Self::Separator => Self::Separator,
        }
    }

    const fn height(&self) -> f32 {
        match self {
            Self::Item { .. } => ROW,
            Self::Separator => SEPARATOR,
        }
    }

    fn view<'a>(self) -> Element<'a, Message> {
        match self {
            Self::Item {
                label,
                keys,
                choice,
                ..
            } => button(
                row![text(label).size(13).width(Fill), text(keys).size(11),].align_y(iced::Center),
            )
            .width(Fill)
            .height(ROW)
            .padding([3, 10])
            .style(style::entry)
            .on_press_maybe(choice.map(Message::Chosen))
            .into(),
            Self::Separator => container(rule::horizontal(1))
                .height(SEPARATOR)
                .padding([4, 6])
                .into(),
        }
    }
}

fn item(label: &'static str, keys: impl Into<String>, choice: Choice) -> Entry {
    Entry::Item {
        option: "",
        label,
        keys: keys.into(),
        choice: Some(choice),
    }
}

fn item_if(allowed: bool, label: &'static str, keys: impl Into<String>, choice: Choice) -> Entry {
    Entry::Item {
        option: "",
        label,
        keys: keys.into(),
        choice: allowed.then_some(choice),
    }
}

fn tidy(entries: impl Iterator<Item = Entry>) -> Vec<Entry> {
    let mut kept: Vec<Entry> = Vec::new();
    for entry in entries {
        let is_separator = matches!(entry, Entry::Separator);
        if is_separator && !matches!(kept.last(), Some(Entry::Item { .. })) {
            continue;
        }
        kept.push(entry);
    }
    if matches!(kept.last(), Some(Entry::Separator)) {
        kept.pop();
    }
    kept
}

fn edit(command: TimelineCommandDto) -> Choice {
    Choice::Edit(vec![command])
}

impl Context<'_> {
    fn keys(&self, shortcut: Shortcut) -> String {
        self.keys.label_of(shortcut, self.language)
    }

    fn shown(&self, spot: Spot) -> Vec<Entry> {
        let own = self.entries(spot).into_iter().filter(|entry| match entry {
            Entry::Item { option, .. } => self.visible.shows(option) || self.is_used(spot, option),
            Entry::Separator => true,
        });
        let mut shown = tidy(own);
        if !shown.is_empty() {
            shown.push(Entry::Separator);
        }
        let label = toolbox::more_label(self.language);
        shown.push(item(label, "", Choice::More(spot)));
        shown
    }

    fn is_used(&self, spot: Spot, option: &str) -> bool {
        match spot {
            Spot::Clip { .. } => self.chosen().any(|clip| is_in_use(clip, option)),
            Spot::Ruler { marker, .. } => marker.is_some() && option == "timeline.marker",
            Spot::Header(id) => {
                let mut tracks = self.timeline.tracks.iter();
                tracks
                    .find(|track| track.id == id)
                    .is_some_and(|track| match option {
                        "track.lock" => track.locked,
                        "track.mute" => track.muted,
                        "track.solo" => track.solo,
                        "track.hide" => track.hidden,
                        "track.sound-effects" => !track.effects.is_untouched(),
                        _ => false,
                    })
            }
            Spot::Lane { .. } => false,
        }
    }

    pub(crate) fn actions(&self, spot: Spot) -> Actions {
        let track = match spot {
            Spot::Clip { clip, .. } => self
                .timeline
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|found| found.id == clip))
                .map(|track| track.id),
            Spot::Lane { track, .. } | Spot::Header(track) => Some(track),
            Spot::Ruler { .. } => None,
        };
        let at = match spot {
            Spot::Clip { at, .. } | Spot::Lane { at, .. } | Spot::Ruler { at, .. } => Some(at),
            Spot::Header(_) => None,
        };
        let lane = track.zip(at).map(|(track, at)| Spot::Lane { track, at });
        let places = [Some(spot), lane, track.map(Spot::Header)];
        let mut actions = Actions::new();
        let mut keep = |entries: Vec<Entry>| {
            let mut own = Actions::new();
            for entry in entries {
                if let Entry::Item {
                    option,
                    label,
                    choice,
                    ..
                } = entry
                {
                    own.entry(option).or_default().push((label, choice));
                }
            }
            for (option, found) in own {
                actions.entry(option).or_insert(found);
            }
        };
        for place in places.into_iter().flatten() {
            keep(self.entries(place));
        }
        keep(self.toolbar());
        actions
    }

    fn toolbar(&self) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let press = |allowed, label, shortcut| item_if(allowed, label, "", Choice::Do(shortcut));
        let mut entries = vec![
            press(
                self.timeline.can_undo,
                pick("Deshacer", "Undo"),
                Shortcut::Undo,
            )
            .of("edit.undo"),
            press(
                self.timeline.can_redo,
                pick("Rehacer", "Redo"),
                Shortcut::Redo,
            )
            .of("edit.redo"),
            press(true, pick("Usar", "Use"), Shortcut::SelectTool).of("edit.select-tool"),
            press(true, pick("Usar", "Use"), Shortcut::BladeTool).of("edit.blade"),
            press(
                true,
                pick("Activar o desactivar", "Turn on or off"),
                Shortcut::Snapping,
            )
            .of("edit.snap"),
            item(
                pick("Crear subtítulos", "Create captions"),
                "",
                edit(TimelineCommandDto::CreateCaptions),
            )
            .of("title.captions"),
            item_if(
                self.timeline.duration_ticks > 0,
                pick("Exportar", "Export"),
                "",
                Choice::Export,
            )
            .of("export.platform"),
        ];
        entries.extend(titles::files(self));
        let is_branded =
            self.timeline.has_brand_clips || self.has_brand && self.timeline.is_branded;
        entries.extend([
            item_if(
                self.has_brand,
                pick("Aplicar mi marca", "Apply my brand"),
                "",
                Choice::Brand(true),
            )
            .of("timeline.brand"),
            item_if(
                is_branded,
                pick("Quitar", "Remove"),
                "",
                Choice::Brand(false),
            )
            .of("timeline.brand"),
        ]);
        entries.extend(self.assembly());
        entries.extend(FormatDto::ALL.into_iter().map(|format| {
            item(
                format.name(),
                "",
                edit(TimelineCommandDto::SetFormat { format }),
            )
            .of("timeline.format")
        }));
        entries.push(
            item(
                pick("Elegir medidas", "Choose the size"),
                "",
                Choice::Canvas,
            )
            .of("timeline.canvas"),
        );
        entries.push(item(pick("Abrir", "Open"), "", Choice::Exchange).of("timeline.import-edit"));
        let can_export = self.timeline.duration_ticks > 0;
        entries.extend(
            [
                "export.format",
                "export.quality",
                "export.range",
                "export.edit",
            ]
            .map(|option| {
                let choice = if option == "export.edit" {
                    Choice::Exchange
                } else {
                    Choice::ExportMore
                };
                item_if(can_export, pick("Abrir", "Open"), "", choice).of(option)
            }),
        );
        entries
    }

    fn entries(&self, spot: Spot) -> Vec<Entry> {
        match spot {
            Spot::Clip { clip, at } => self
                .timeline
                .tracks
                .iter()
                .find_map(|track| {
                    let clip = track.clips.iter().find(|found| found.id == clip)?;
                    Some(self.clip(track, clip, at))
                })
                .unwrap_or_default(),
            Spot::Lane { track, at } => self.lane(track, at),
            Spot::Header(track) => self
                .timeline
                .tracks
                .iter()
                .find(|found| found.id == track)
                .map_or_default(|track| self.header(track)),
            Spot::Ruler { marker, at } => self.ruler(marker, at),
        }
    }

    fn paste(&self, at: i64) -> [Entry; 2] {
        let pick = |spanish, english| self.language.pick(spanish, english);
        [
            item_if(
                self.can_paste,
                pick("Pegar aquí", "Paste here"),
                "",
                Choice::Paste {
                    at,
                    mode: PlaceMode::Overwrite,
                },
            )
            .of("clip.paste"),
            item_if(
                self.can_paste,
                pick(
                    "Pegar aquí desplazando el resto",
                    "Paste here, pushing the rest",
                ),
                "",
                Choice::Paste {
                    at,
                    mode: PlaceMode::Insert,
                },
            )
            .of("clip.paste-insert"),
        ]
    }

    fn chosen(&self) -> impl Iterator<Item = &ClipDto> {
        self.timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| self.selection.contains(&clip.id))
    }

    fn clip(&self, track: &TrackDto, clip: &ClipDto, at: i64) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let ids: Vec<_> = self.selection.iter().copied().collect();
        let end = clip.start_ticks + clip.duration_ticks;
        let inside = clip.start_ticks < at && at < end;
        let trim = |edge, delta_ticks| {
            edit(TimelineCommandDto::Trim {
                clip: clip.id,
                edge,
                delta_ticks,
                style: TrimStyle::Ripple,
            })
        };
        let remove = |ripple| {
            edit(TimelineCommandDto::RemoveClips {
                clips: ids.clone(),
                ripple,
            })
        };
        let mut entries = vec![
            item_if(
                inside,
                pick("Dividir el clip aquí", "Split clip here"),
                "",
                edit(TimelineCommandDto::Split {
                    clip: clip.id,
                    at_ticks: at,
                }),
            )
            .of("edit.split"),
            item_if(
                inside,
                pick("Quitar lo anterior a este punto", "Trim start to here"),
                "",
                trim(ClipEdge::Start, at - clip.start_ticks),
            )
            .of("edit.trim-start"),
            item_if(
                inside,
                pick("Quitar lo posterior a este punto", "Trim end to here"),
                "",
                trim(ClipEdge::End, at - end),
            )
            .of("edit.trim-end"),
            Entry::Separator,
            item(pick("Cortar", "Cut"), self.keys(Shortcut::Cut), Choice::Cut).of("clip.cut"),
            item(
                pick("Copiar", "Copy"),
                self.keys(Shortcut::Copy),
                Choice::Copy,
            )
            .of("clip.copy"),
        ];
        entries.extend(self.paste(at));
        entries.push(
            item(
                pick("Duplicar", "Duplicate"),
                self.keys(Shortcut::Duplicate),
                Choice::Duplicate,
            )
            .of("clip.duplicate"),
        );
        entries.extend(self.settings());
        entries.extend([
            Entry::Separator,
            item(
                pick("Borrar", "Delete"),
                self.keys(Shortcut::Remove),
                remove(false),
            )
            .of("clip.delete"),
            item(
                pick("Borrar y cerrar el hueco", "Ripple delete"),
                self.keys(Shortcut::RippleRemove),
                remove(true),
            )
            .of("clip.ripple-delete"),
            Entry::Separator,
        ]);
        entries.extend(self.states(&ids));
        entries.extend(self.grouping(&ids));
        entries.push(Entry::Separator);
        entries.extend(self.nesting(clip, ids));
        if matches!(clip.kind, ClipKind::Asset { .. } | ClipKind::Nested { .. }) {
            entries.push(Entry::Separator);
            entries.extend(self.speeds(clip));
            entries.extend(self.sources(track, clip, at));
        }
        if track.kind == TrackType::Video {
            entries.push(self.transition(clip));
        }
        entries.extend(self.rhythm(track, clip));
        entries.extend(titles::on_caption(self, clip, at));
        entries
    }

    fn states(&self, ids: &[Uuid]) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let enabled = self.chosen().any(|clip| !clip.disabled);
        let label = if enabled {
            pick("Desactivar", "Disable")
        } else {
            pick("Activar", "Enable")
        };
        let mut entries = vec![
            item(
                label,
                self.keys(Shortcut::Disable),
                edit(TimelineCommandDto::SetDisabled {
                    clips: ids.to_vec(),
                    disabled: enabled,
                }),
            )
            .of("clip.disable"),
        ];
        let links: HashSet<_> = self.chosen().filter_map(|clip| clip.link_id).collect();
        if links.is_empty() {
            entries.push(
                item_if(
                    ids.len() > 1,
                    pick("Vincular los clips elegidos", "Link chosen clips"),
                    "",
                    edit(TimelineCommandDto::Link {
                        clips: ids.to_vec(),
                    }),
                )
                .of("clip.link"),
            );
        } else {
            let clips = self
                .timeline
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| clip.link_id.is_some_and(|link| links.contains(&link)))
                .map(|clip| clip.id)
                .collect();
            entries.push(
                item(
                    pick("Separar vídeo y audio", "Unlink picture and sound"),
                    "",
                    edit(TimelineCommandDto::Unlink { clips }),
                )
                .of("clip.link"),
            );
        }
        entries
    }

    fn nesting(&self, clip: &ClipDto, clips: Vec<Uuid>) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let mut entries = vec![
            item(
                pick("Anidar", "Nest"),
                "",
                edit(TimelineCommandDto::Nest { clips }),
            )
            .of("clip.nest"),
        ];
        if matches!(clip.kind, ClipKind::Nested { .. }) {
            entries.extend([
                item(
                    pick("Abrir lo anidado", "Open nested clip"),
                    "",
                    Choice::Open(clip.id),
                )
                .of("clip.open-nested"),
                item(
                    pick("Desanidar", "Unnest"),
                    "",
                    edit(TimelineCommandDto::Unnest { clip: clip.id }),
                )
                .of("clip.unnest"),
            ]);
        }
        entries
    }

    fn rhythm(&self, track: &TrackDto, clip: &ClipDto) -> Vec<Entry> {
        let is_asset = matches!(clip.kind, ClipKind::Asset { .. });
        let is_nested = matches!(clip.kind, ClipKind::Nested { .. });
        let can_cut = track.kind == TrackType::Video && (is_asset || is_nested);
        let offered = [
            (can_cut, "edit.cut-on-beat", Choice::CutOnBeat),
            (is_asset, "edit.remove-pauses", Choice::FindPauses),
        ];
        let shown = offered.into_iter().filter(|(offers, ..)| *offers);
        let entries: Vec<_> = shown
            .filter_map(|(_, id, choice)| {
                let name = contracts::option(id)?.name;
                let label = self.language.pick(name.spanish, name.english);
                Some(item(label, "", choice).of(id))
            })
            .collect();
        if entries.is_empty() {
            return entries;
        }
        std::iter::once(Entry::Separator).chain(entries).collect()
    }

    fn speeds(&self, clip: &ClipDto) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        [
            (pick("Velocidad 50 %", "Speed 50%"), 50.0),
            (pick("Velocidad normal", "Normal speed"), 100.0),
            (pick("Velocidad 150 %", "Speed 150%"), 150.0),
            (pick("Velocidad 200 %", "Speed 200%"), 200.0),
        ]
        .into_iter()
        .map(|(label, percent)| {
            let differs = (clip.speed_percent - percent).abs() > 0.5;
            item_if(
                differs,
                label,
                "",
                edit(TimelineCommandDto::SetSpeed {
                    clip: clip.id,
                    percent,
                }),
            )
            .of("speed.constant")
        })
        .collect()
    }

    fn transition(&self, clip: &ClipDto) -> Entry {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let (label, transition) = if clip.transition.is_some() {
            (pick("Quitar la transición", "Remove transition"), None)
        } else {
            (
                pick("Añadir fundido al inicio", "Add dissolve at the start"),
                Some(TransitionDto {
                    style: TransitionStyle::Dissolve,
                    duration_ticks: TICKS_PER_SECOND / 2,
                    curve: contracts::Curve::Linear,
                }),
            )
        };
        item(
            label,
            "",
            edit(TimelineCommandDto::SetTransition {
                clip: clip.id,
                transition,
            }),
        )
        .of("transition.start")
    }

    fn insertions(&self, at: i64) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let mut entries = vec![
            item(
                pick("Añadir título aquí", "Add title here"),
                "",
                Choice::Title(at),
            )
            .of("title.add"),
            item(
                pick("Añadir capa de ajuste aquí", "Add adjustment layer here"),
                "",
                edit(TimelineCommandDto::PlaceAdjustment {
                    at_ticks: at,
                    duration_ticks: 5 * TICKS_PER_SECOND,
                }),
            )
            .of("timeline.adjustment"),
            item(
                pick("Añadir marcador aquí", "Add marker here"),
                "",
                edit(TimelineCommandDto::AddMarker {
                    at_ticks: at,
                    label: String::new(),
                }),
            )
            .of("timeline.marker"),
            item(
                pick("Dividir todas las pistas aquí", "Split all tracks here"),
                "",
                edit(TimelineCommandDto::SplitAll { at_ticks: at }),
            )
            .of("edit.split-all"),
        ];
        entries.extend(titles::ready(self, at));
        entries.push(titles::sticker(self.language, at));
        entries.extend(titles::shapes(self.language, at));
        entries
    }

    fn lane(&self, id: Uuid, at: i64) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let gap = self
            .timeline
            .tracks
            .iter()
            .find(|track| track.id == id)
            .is_some_and(|track| track.clips.iter().any(|clip| clip.start_ticks > at));
        let mut entries = self.paste(at).to_vec();
        entries.extend([
            item_if(
                gap,
                pick("Cerrar este hueco", "Close this gap"),
                "",
                edit(TimelineCommandDto::CloseGap {
                    track: id,
                    at_ticks: at,
                }),
            )
            .of("edit.close-gap"),
            item(
                pick("Elegir todo desde aquí", "Select all from here"),
                "",
                Choice::SelectFrom(at),
            )
            .of("edit.select-from"),
        ]);
        entries.extend(self.gaps(id));
        entries.push(Entry::Separator);
        entries.extend(self.insertions(at));
        entries
    }

    fn ruler(&self, marker: Option<Uuid>, at: i64) -> Vec<Entry> {
        let mut entries = self.marks(marker);
        entries.extend(self.insertions(at));
        if let Some(marker) = marker {
            entries.insert(
                0,
                item(
                    self.language
                        .pick("Quitar este marcador", "Remove this marker"),
                    "",
                    edit(TimelineCommandDto::RemoveMarker { marker }),
                )
                .of("timeline.marker"),
            );
        }
        entries
    }

    fn track_effects(&self, track: &TrackDto) -> Entry {
        let label = self.language.pick(
            "Efectos de sonido de la pista…",
            "Sound effects of the track…",
        );
        let choice = Choice::TrackEffects(track.id);
        item_if(!track.clips.is_empty(), label, "", choice).of("track.sound-effects")
    }

    fn header(&self, track: &TrackDto) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let toggle = |label, switch| {
            let option = match switch {
                Switch::Lock => "track.lock",
                Switch::Mute => "track.mute",
                Switch::Solo => "track.solo",
                Switch::Hide => "track.hide",
            };
            item(label, "", Choice::Toggle(track.id, switch)).of(option)
        };
        let mut entries = vec![toggle(
            if track.locked {
                pick("Desbloquear pista", "Unlock track")
            } else {
                pick("Bloquear pista", "Lock track")
            },
            Switch::Lock,
        )];
        if track.kind == TrackType::Audio {
            entries.push(toggle(
                if track.muted {
                    pick("Activar el sonido", "Unmute track")
                } else {
                    pick("Silenciar pista", "Mute track")
                },
                Switch::Mute,
            ));
            entries.push(toggle(
                if track.solo {
                    pick("Volver a oír todas las pistas", "Hear every track again")
                } else {
                    pick("Oír solo esta pista", "Solo track")
                },
                Switch::Solo,
            ));
            entries.push(self.track_effects(track));
        } else {
            entries.push(toggle(
                if track.hidden {
                    pick("Mostrar pista", "Show track")
                } else {
                    pick("Ocultar pista", "Hide track")
                },
                Switch::Hide,
            ));
        }
        entries.extend([
            Entry::Separator,
            item(
                pick("Añadir pista de vídeo", "Add video track"),
                "",
                edit(TimelineCommandDto::AddTrack {
                    kind: TrackType::Video,
                }),
            )
            .of("track.add-video"),
            item(
                pick("Añadir pista de audio", "Add audio track"),
                "",
                edit(TimelineCommandDto::AddTrack {
                    kind: TrackType::Audio,
                }),
            )
            .of("track.add-audio"),
            item_if(
                !track.locked,
                pick("Borrar esta pista", "Delete this track"),
                "",
                edit(TimelineCommandDto::RemoveTrack { track: track.id }),
            )
            .of("track.delete"),
        ]);
        entries
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use contracts::{PickedByDto, StartSetDto, ToolViewDto, option, options};

    fn labels(entries: &[Entry]) -> Vec<&'static str> {
        let label = |entry: &Entry| match entry {
            Entry::Item { label, .. } => *label,
            Entry::Separator => "-",
        };
        entries.iter().map(label).collect()
    }

    pub(crate) fn seen(
        visible: &Visible,
        change: impl FnOnce(&mut ClipDto),
    ) -> (Vec<&'static str>, Actions) {
        let mut timeline = crate::nested::tests::nested_timeline();
        let clip = &mut timeline.tracks[0].clips[0];
        change(clip);
        let (clip, at) = (clip.id, clip.start_ticks + TICKS_PER_SECOND);
        let context = Context {
            timeline: &timeline,
            selection: &HashSet::from([clip]),
            can_paste: false,
            has_brand: false,
            has_source: false,
            marked: None,
            keys: &Keys::default(),
            visible,
            language: Language::Spanish,
        };
        let spot = Spot::Clip { clip, at };
        (labels(&context.shown(spot)), context.actions(spot))
    }

    #[test]
    fn a_long_menu_can_be_scrolled_to_its_end_in_a_small_window() {
        let timeline = crate::nested::tests::nested_timeline();
        let clip = timeline.tracks[0].clips[0].id;
        let context = Context {
            timeline: &timeline,
            selection: &HashSet::from([clip]),
            can_paste: false,
            has_brand: false,
            has_source: false,
            marked: None,
            keys: &Keys::default(),
            visible: &Visible::of(ToolViewDto::of(StartSetDto::All, PickedByDto::User)),
            language: Language::Spanish,
        };
        let menu = Menu {
            spot: Spot::Clip { clip, at: 0 },
            at: Point::new(200.0, 300.0),
        };
        let size = Size::new(1366.0, 700.0);
        let page = space().width(Fill).height(Fill).into();
        let shown = menu.over(page, &context, size);
        let mut screen = iced_test::Simulator::with_size(iced::Settings::default(), size, shown);
        screen.point_at(Point::new(300.0, 300.0));
        let delta = iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -5000.0 };
        let wheel = iced::mouse::Event::WheelScrolled { delta };
        screen.simulate([iced::Event::Mouse(wheel)]);
        screen.point_at(Point::new(300.0, size.height - 25.0));
        screen.simulate(iced_test::simulator::click());
        let pressed: Vec<_> = screen.into_messages().collect();
        assert!(
            matches!(pressed[..], [Message::Chosen(Choice::More(_))]),
            "{pressed:?}"
        );
    }

    pub(crate) fn nothing() -> ToolViewDto {
        let mut view = ToolViewDto::of(StartSetDto::Basic, PickedByDto::User);
        for option in options() {
            view.pin(option, false);
        }
        view
    }

    #[test]
    fn only_chosen_and_used_entries_are_listed_and_the_rest_is_one_step_away() {
        let mut view = nothing();
        view.pin(option("edit.split").unwrap(), true);
        view.pin(option("clip.delete").unwrap(), true);
        let (shown, _) = seen(&Visible::of(view.clone()), |_| {});
        let inside = ["Abrir lo anidado", "Desanidar"];
        assert_eq!(shown[..3], ["Dividir el clip aquí", "-", "Borrar"]);
        assert_eq!(shown[4..6], inside);
        assert_eq!(shown[shown.len() - 2..], ["-", "Más opciones…"]);
        assert_eq!(shown.len(), 8);
        let (shown, _) = seen(&Visible::of(view), |clip| clip.speed_percent = 200.0);
        assert!(shown.contains(&"Velocidad normal"));
    }

    #[test]
    fn everything_hidden_still_leaves_the_way_to_the_options() {
        let (shown, actions) = seen(&Visible::of(nothing()), |_| {});
        assert_eq!(shown.last(), Some(&"Más opciones…"));
        for id in ["edit.split", "clip.nest", "track.lock", "edit.undo"] {
            assert!(actions.contains_key(id), "{id}");
        }
        assert_eq!(actions["speed.constant"].len(), 4);
        assert!(!actions.contains_key(""));
    }

    #[test]
    fn a_brand_in_the_video_can_be_removed_without_a_kit() {
        let removal = |has_brand_clips| {
            let timeline = TimelineDto {
                has_brand_clips,
                ..crate::nested::tests::nested_timeline()
            };
            let context = Context {
                timeline: &timeline,
                selection: &HashSet::new(),
                can_paste: false,
                has_brand: false,
                has_source: false,
                marked: None,
                keys: &Keys::default(),
                visible: &Visible::default(),
                language: Language::Spanish,
            };
            let at = 0;
            let mut actions = context.actions(Spot::Ruler { marker: None, at });
            actions.remove("timeline.brand").unwrap().pop().unwrap().1
        };
        assert!(removal(false).is_none());
        assert!(matches!(removal(true), Some(Choice::Brand(false))));
    }

    #[test]
    fn the_editing_options_without_a_clip_can_be_used_from_the_list() {
        let (_, actions) = seen(&Visible::of(nothing()), |_| {});
        for id in [
            "edit.close-all-gaps",
            "edit.lift",
            "edit.extract",
            "edit.three-point",
            "edit.find-use",
            "timeline.marks",
            "timeline.marker-list",
            "timeline.versions",
        ] {
            assert!(actions.contains_key(id), "{id}");
        }
    }

    #[test]
    fn every_entry_belongs_to_an_option_of_the_catalogue() {
        let (_, actions) = seen(&Visible::default(), |_| {});
        for id in actions.keys() {
            assert!(option(id).is_some(), "{id}");
        }
    }
}
