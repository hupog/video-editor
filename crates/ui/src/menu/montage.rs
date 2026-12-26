use super::{Choice, Context, Entry, edit, item, item_if};
use crate::keys::Shortcut;
use crate::montage::{FREEZE_TICKS, Message, Panel};
use crate::source::Mark;
use contracts::{ClipDto, ClipKind, MontageDto, TrackDto, TrackType};
use uuid::Uuid;

fn act(message: Message) -> Choice {
    Choice::Montage(message)
}

impl Context<'_> {
    pub(super) fn settings(&self) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        vec![
            item_if(
                self.can_paste,
                pick("Pegar ajustes…", "Paste settings…"),
                self.keys(Shortcut::PasteSettings),
                act(Message::PanelChosen(Some(Panel::Paste))),
            ),
            item(
                pick("Quitar ajustes…", "Remove settings…"),
                "",
                act(Message::PanelChosen(Some(Panel::Clear))),
            ),
        ]
    }

    pub(super) fn grouping(&self, ids: &[Uuid]) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let mut entries = vec![item(
            pick(
                "Pedir un cambio a la IA solo aquí…",
                "Ask the AI for a change only here…",
            ),
            "",
            act(Message::LimitToClips),
        )];
        let grouped = self.chosen().any(|clip| clip.details.group.is_some());
        if grouped {
            entries.push(item(
                pick("Desagrupar", "Ungroup"),
                self.keys(Shortcut::Group),
                edit(
                    MontageDto::Ungroup {
                        clips: ids.to_vec(),
                    }
                    .into(),
                ),
            ));
        } else {
            entries.push(item_if(
                ids.len() > 1,
                pick("Agrupar los clips elegidos", "Group chosen clips"),
                self.keys(Shortcut::Group),
                edit(
                    MontageDto::Group {
                        clips: ids.to_vec(),
                    }
                    .into(),
                ),
            ));
        }
        entries
    }

    pub(super) fn sources(&self, track: &TrackDto, clip: &ClipDto, at: i64) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let is_media = matches!(clip.kind, ClipKind::Asset { .. });
        let plays = is_media || matches!(clip.kind, ClipKind::Nested { .. });
        let mut entries = Vec::new();
        if plays && track.kind == TrackType::Video && !clip.details.still {
            entries.push(item_if(
                clip.contains(at),
                pick(
                    "Congelar la imagen aquí (2 s)",
                    "Freeze the picture here (2 s)",
                ),
                "",
                edit(
                    MontageDto::Freeze {
                        clip: clip.id,
                        at_ticks: at,
                        duration_ticks: FREEZE_TICKS,
                    }
                    .into(),
                ),
            ));
        }
        if plays && !clip.details.still {
            let label = if clip.details.backward {
                pick("Reproducir hacia delante", "Play forwards")
            } else {
                pick("Reproducir al revés", "Play backwards")
            };
            entries.push(item(
                label,
                "",
                edit(
                    MontageDto::SetBackward {
                        clip: clip.id,
                        backward: !clip.details.backward,
                    }
                    .into(),
                ),
            ));
        }
        if is_media {
            entries.push(item(
                pick("Cortar por escenas", "Cut by scenes"),
                "",
                act(Message::SplitScenes(clip.id)),
            ));
            entries.push(item(
                pick("Buscar en el origen", "Find in the source"),
                self.keys(Shortcut::MatchFrame),
                act(Message::FindSource(clip.id)),
            ));
        }
        if plays {
            entries.push(item_if(
                self.has_source,
                pick(
                    "Sustituir por lo abierto en Origen",
                    "Replace with what is open in Source",
                ),
                "",
                act(Message::Replace(clip.id)),
            ));
        }
        entries
    }

    pub(super) fn gaps(&self, track: Uuid) -> [Entry; 2] {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let close = |track| edit(MontageDto::CloseGaps { track }.into());
        [
            item(
                pick(
                    "Cerrar los huecos de la pista",
                    "Close the gaps of the track",
                ),
                "",
                close(Some(track)),
            ),
            item(
                pick("Cerrar todos los huecos", "Close every gap"),
                "",
                close(None),
            ),
        ]
    }

    pub(super) fn marks(&self, marker: Option<Uuid>) -> Vec<Entry> {
        let pick = |spanish, english| self.language.pick(spanish, english);
        let mark = |mark| act(Message::Marked(mark));
        let mut entries = Vec::new();
        if let Some(marker) = marker {
            entries.push(item(
                pick("Nombre, color y nota…", "Name, color and note…"),
                "",
                act(Message::MarkerChosen(marker)),
            ));
        }
        entries.extend([
            item(
                pick("Marcar entrada en el cursor", "Mark in at the playhead"),
                self.keys(Shortcut::Mark(Mark::In)),
                mark(Mark::In),
            ),
            item(
                pick("Marcar salida en el cursor", "Mark out at the playhead"),
                self.keys(Shortcut::Mark(Mark::Out)),
                mark(Mark::Out),
            ),
            item_if(
                self.is_marked,
                pick("Levantar entre las marcas", "Lift between the marks"),
                self.keys(Shortcut::Lift),
                act(Message::ClearMarked(false)),
            ),
            item_if(
                self.is_marked,
                pick("Extraer entre las marcas", "Extract between the marks"),
                self.keys(Shortcut::Extract),
                act(Message::ClearMarked(true)),
            ),
            item(
                pick("Lista de marcadores", "List of markers"),
                "",
                act(Message::PanelChosen(Some(Panel::Markers))),
            ),
            Entry::Separator,
        ]);
        entries
    }
}
