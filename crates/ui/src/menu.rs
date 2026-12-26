use crate::editor::Message;
use crate::focus::{self, button};
use crate::keys::{Keys, Shortcut};
use crate::style;
use crate::texts::Language;
use crate::timeline::{Spot, Switch};
use contracts::{
    ClipDto, ClipEdge, ClipKind, PlaceMode, TICKS_PER_SECOND, TimelineCommandDto, TimelineDto,
    TrackDto, TrackType, TransitionDto, TransitionStyle, TrimStyle,
};
use iced::widget::{Column, container, mouse_area, opaque, pin, row, rule, space, stack, text};
use iced::{Element, Fill, Point, Size};
use std::collections::HashSet;
use uuid::Uuid;

const WIDTH: f32 = 290.0;
const ROW: f32 = 27.0;
const SEPARATOR: f32 = 9.0;
const PADDING: f32 = 5.0;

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
    CutOnBeat,
    FindPauses,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Menu {
    pub(crate) spot: Spot,
    pub(crate) at: Point,
}

#[derive(Clone, Debug)]
enum Entry {
    Item {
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
    pub(crate) keys: &'a Keys,
    pub(crate) language: Language,
}

impl Menu {
    pub(crate) fn over<'a>(
        self,
        page: Element<'a, Message>,
        context: &Context<'_>,
        window: Size,
    ) -> Element<'a, Message> {
        let entries = context.entries(self.spot);
        let height = entries.iter().map(Entry::height).sum::<f32>() + 2.0 * PADDING;
        let x = self.at.x.min(window.width - WIDTH - 4.0).max(0.0);
        let y = self.at.y.min(window.height - height - 4.0).max(0.0);
        let list = entries
            .into_iter()
            .fold(Column::new(), |list, entry| list.push(entry.view()));
        let panel = container(list)
            .id(focus::MENU)
            .width(WIDTH)
            .padding(PADDING)
            .style(style::menu);
        let outside = mouse_area(space().width(Fill).height(Fill))
            .on_press(Message::MenuClosed)
            .on_right_press(Message::MenuClosed);
        stack![page, opaque(outside), pin(opaque(panel)).x(x).y(y)].into()
    }
}

impl Entry {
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
        label,
        keys: keys.into(),
        choice: Some(choice),
    }
}

fn item_if(allowed: bool, label: &'static str, keys: impl Into<String>, choice: Choice) -> Entry {
    Entry::Item {
        label,
        keys: keys.into(),
        choice: allowed.then_some(choice),
    }
}

fn edit(command: TimelineCommandDto) -> Choice {
    Choice::Edit(vec![command])
}

impl Context<'_> {
    fn keys(&self, shortcut: Shortcut) -> String {
        self.keys.label_of(shortcut, self.language)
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
            ),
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
            ),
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
            ),
            item_if(
                inside,
                pick("Quitar lo anterior a este punto", "Trim start to here"),
                "",
                trim(ClipEdge::Start, at - clip.start_ticks),
            ),
            item_if(
                inside,
                pick("Quitar lo posterior a este punto", "Trim end to here"),
                "",
                trim(ClipEdge::End, at - end),
            ),
            Entry::Separator,
            item(pick("Cortar", "Cut"), self.keys(Shortcut::Cut), Choice::Cut),
            item(
                pick("Copiar", "Copy"),
                self.keys(Shortcut::Copy),
                Choice::Copy,
            ),
        ];
        entries.extend(self.paste(at));
        entries.extend([
            item(
                pick("Duplicar", "Duplicate"),
                self.keys(Shortcut::Duplicate),
                Choice::Duplicate,
            ),
            Entry::Separator,
            item(
                pick("Borrar", "Delete"),
                self.keys(Shortcut::Remove),
                remove(false),
            ),
            item(
                pick("Borrar y cerrar el hueco", "Ripple delete"),
                self.keys(Shortcut::RippleRemove),
                remove(true),
            ),
            Entry::Separator,
        ]);
        entries.extend(self.states(&ids));
        entries.push(Entry::Separator);
        entries.extend(self.nesting(clip, ids));
        if matches!(clip.kind, ClipKind::Asset { .. } | ClipKind::Nested { .. }) {
            entries.push(Entry::Separator);
            entries.extend(self.speeds(clip));
        }
        if track.kind == TrackType::Video {
            entries.push(self.transition(clip));
        }
        entries.extend(self.rhythm(track, clip));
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
        let mut entries = vec![item(
            label,
            self.keys(Shortcut::Disable),
            edit(TimelineCommandDto::SetDisabled {
                clips: ids.to_vec(),
                disabled: enabled,
            }),
        )];
        let links: HashSet<_> = self.chosen().filter_map(|clip| clip.link_id).collect();
        if links.is_empty() {
            entries.push(item_if(
                ids.len() > 1,
                pick("Vincular los clips elegidos", "Link chosen clips"),
                "",
                edit(TimelineCommandDto::Link {
                    clips: ids.to_vec(),
                }),
            ));
        } else {
            let clips = self
                .timeline
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| clip.link_id.is_some_and(|link| links.contains(&link)))
                .map(|clip| clip.id)
                .collect();
            entries.push(item(
                pick("Separar vídeo y audio", "Unlink picture and sound"),
                "",
                edit(TimelineCommandDto::Unlink { clips }),
            ));
        }
        entries
    }

    fn nesting(&self, clip: &ClipDto, clips: Vec<Uuid>) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let mut entries = vec![item(
            pick("Anidar", "Nest"),
            "",
            edit(TimelineCommandDto::Nest { clips }),
        )];
        if matches!(clip.kind, ClipKind::Nested { .. }) {
            entries.extend([
                item(
                    pick("Abrir lo anidado", "Open nested clip"),
                    "",
                    Choice::Open(clip.id),
                ),
                item(
                    pick("Desanidar", "Unnest"),
                    "",
                    edit(TimelineCommandDto::Unnest { clip: clip.id }),
                ),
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
                Some(item(
                    self.language.pick(name.spanish, name.english),
                    "",
                    choice,
                ))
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
    }

    fn insertions(&self, at: i64) -> [Entry; 4] {
        let pick = |spanish, english| self.language.pick(spanish, english);
        [
            item(
                pick("Añadir título aquí", "Add title here"),
                "",
                Choice::Title(at),
            ),
            item(
                pick("Añadir capa de ajuste aquí", "Add adjustment layer here"),
                "",
                edit(TimelineCommandDto::PlaceAdjustment {
                    at_ticks: at,
                    duration_ticks: 5 * TICKS_PER_SECOND,
                }),
            ),
            item(
                pick("Añadir marcador aquí", "Add marker here"),
                "",
                edit(TimelineCommandDto::AddMarker {
                    at_ticks: at,
                    label: String::new(),
                }),
            ),
            item(
                pick("Dividir todas las pistas aquí", "Split all tracks here"),
                "",
                edit(TimelineCommandDto::SplitAll { at_ticks: at }),
            ),
        ]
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
            ),
            item(
                pick("Elegir todo desde aquí", "Select all from here"),
                "",
                Choice::SelectFrom(at),
            ),
            Entry::Separator,
        ]);
        entries.extend(self.insertions(at));
        entries
    }

    fn ruler(&self, marker: Option<Uuid>, at: i64) -> Vec<Entry> {
        let mut entries = self.insertions(at).to_vec();
        if let Some(marker) = marker {
            entries.insert(
                0,
                item(
                    self.language
                        .pick("Quitar este marcador", "Remove this marker"),
                    "",
                    edit(TimelineCommandDto::RemoveMarker { marker }),
                ),
            );
        }
        entries
    }

    fn header(&self, track: &TrackDto) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let toggle = |label, switch| item(label, "", Choice::Toggle(track.id, switch));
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
            ),
            item(
                pick("Añadir pista de audio", "Add audio track"),
                "",
                edit(TimelineCommandDto::AddTrack {
                    kind: TrackType::Audio,
                }),
            ),
            item_if(
                !track.locked,
                pick("Borrar esta pista", "Delete this track"),
                "",
                edit(TimelineCommandDto::RemoveTrack { track: track.id }),
            ),
        ]);
        entries
    }
}
