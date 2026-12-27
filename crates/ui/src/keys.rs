use crate::lanes::Step;
use crate::source::Mark;
use crate::texts::Language;
use contracts::PlaceMode;
use iced::keyboard::key::Named;
use iced::keyboard::{Event, Key, Modifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    PlayPause,
    Pause,
    Play,
    Back,
    Frames(i64),
    PreviousEdit,
    NextEdit,
    Start,
    End,
    Split,
    SplitAll,
    TrimStart,
    TrimEnd,
    Remove,
    RippleRemove,
    Undo,
    Redo,
    Copy,
    Cut,
    Duplicate,
    Dismiss,
    Paste,
    SelectAll,
    Marker,
    SelectTool,
    BladeTool,
    Snapping,
    Disable,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Mark(Mark),
    Place(PlaceMode),
    Camera(usize),
    Clip(Step),
    PasteSettings,
    Lift,
    Extract,
    MatchFrame,
    Freeze,
    Group,
}

pub(crate) struct Action {
    pub(crate) id: &'static str,
    shortcut: Shortcut,
    spanish: &'static str,
    english: &'static str,
    usual: &'static [&'static str],
}

const fn action(
    id: &'static str,
    shortcut: Shortcut,
    spanish: &'static str,
    english: &'static str,
    usual: &'static [&'static str],
) -> Action {
    Action {
        id,
        shortcut,
        spanish,
        english,
        usual,
    }
}

const fn camera(
    id: &'static str,
    number: usize,
    spanish: &'static str,
    english: &'static str,
    usual: &'static [&'static str],
) -> Action {
    action(id, Shortcut::Camera(number), spanish, english, usual)
}

const ESCAPE: &str = "Escape";

pub(crate) const ACTIONS: [Action; 57] = [
    action(
        "play-pause",
        Shortcut::PlayPause,
        "Reproducir o pausar",
        "Play or pause",
        &["Space"],
    ),
    action("play", Shortcut::Play, "Reproducir", "Play", &["L"]),
    action("pause", Shortcut::Pause, "Pausar", "Pause", &["K"]),
    action(
        "back",
        Shortcut::Back,
        "Retroceder un segundo",
        "Back one second",
        &["J"],
    ),
    action(
        "previous-frame",
        Shortcut::Frames(-1),
        "Fotograma anterior",
        "Previous frame",
        &["ArrowLeft"],
    ),
    action(
        "next-frame",
        Shortcut::Frames(1),
        "Fotograma siguiente",
        "Next frame",
        &["ArrowRight"],
    ),
    action(
        "back-10",
        Shortcut::Frames(-10),
        "Retroceder 10 fotogramas",
        "Back 10 frames",
        &["Shift+ArrowLeft"],
    ),
    action(
        "forward-10",
        Shortcut::Frames(10),
        "Avanzar 10 fotogramas",
        "Forward 10 frames",
        &["Shift+ArrowRight"],
    ),
    action(
        "previous-edit",
        Shortcut::PreviousEdit,
        "Corte anterior",
        "Previous edit",
        &["ArrowUp"],
    ),
    action(
        "next-edit",
        Shortcut::NextEdit,
        "Corte siguiente",
        "Next edit",
        &["ArrowDown"],
    ),
    action(
        "start",
        Shortcut::Start,
        "Ir al principio",
        "Go to start",
        &["Home"],
    ),
    action("end", Shortcut::End, "Ir al final", "Go to end", &["End"]),
    action(
        "split",
        Shortcut::Split,
        "Dividir en el cursor",
        "Split at playhead",
        &["Ctrl+K"],
    ),
    action(
        "split-all",
        Shortcut::SplitAll,
        "Dividir todas las pistas",
        "Split every track",
        &["Ctrl+Shift+K"],
    ),
    action(
        "trim-start",
        Shortcut::TrimStart,
        "Quitar lo anterior al cursor",
        "Trim start to playhead",
        &["Q"],
    ),
    action(
        "trim-end",
        Shortcut::TrimEnd,
        "Quitar lo posterior al cursor",
        "Trim end to playhead",
        &["W"],
    ),
    action(
        "remove",
        Shortcut::Remove,
        "Borrar",
        "Delete",
        &["Delete", "Backspace"],
    ),
    action(
        "ripple-remove",
        Shortcut::RippleRemove,
        "Borrar y cerrar el hueco",
        "Ripple delete",
        &["Shift+Delete", "Shift+Backspace"],
    ),
    action("undo", Shortcut::Undo, "Deshacer", "Undo", &["Ctrl+Z"]),
    action(
        "redo",
        Shortcut::Redo,
        "Rehacer",
        "Redo",
        &["Ctrl+Shift+Z", "Ctrl+Y"],
    ),
    action("cut", Shortcut::Cut, "Cortar", "Cut", &["Ctrl+X"]),
    action("copy", Shortcut::Copy, "Copiar", "Copy", &["Ctrl+C"]),
    action("paste", Shortcut::Paste, "Pegar", "Paste", &["Ctrl+V"]),
    action(
        "duplicate",
        Shortcut::Duplicate,
        "Duplicar",
        "Duplicate",
        &["Ctrl+D"],
    ),
    action(
        "select-all",
        Shortcut::SelectAll,
        "Seleccionar todo",
        "Select all",
        &["Ctrl+A"],
    ),
    action(
        "disable",
        Shortcut::Disable,
        "Activar o desactivar",
        "Enable or disable",
        &["D"],
    ),
    action(
        "marker",
        Shortcut::Marker,
        "Añadir marcador",
        "Add marker",
        &["M"],
    ),
    action(
        "select-tool",
        Shortcut::SelectTool,
        "Herramienta de selección",
        "Selection tool",
        &["V"],
    ),
    action(
        "blade-tool",
        Shortcut::BladeTool,
        "Cuchilla",
        "Blade",
        &["B", "C"],
    ),
    action("snapping", Shortcut::Snapping, "Imán", "Snapping", &["S"]),
    action(
        "mark-in",
        Shortcut::Mark(Mark::In),
        "Marcar entrada",
        "Mark in",
        &["I"],
    ),
    action(
        "mark-out",
        Shortcut::Mark(Mark::Out),
        "Marcar salida",
        "Mark out",
        &["O"],
    ),
    action(
        "insert",
        Shortcut::Place(PlaceMode::Insert),
        "Insertar",
        "Insert",
        &[","],
    ),
    action(
        "overwrite",
        Shortcut::Place(PlaceMode::Overwrite),
        "Sobrescribir",
        "Overwrite",
        &["."],
    ),
    action(
        "zoom-in",
        Shortcut::ZoomIn,
        "Acercar",
        "Zoom in",
        &["+", "="],
    ),
    action("zoom-out", Shortcut::ZoomOut, "Alejar", "Zoom out", &["-"]),
    action(
        "zoom-fit",
        Shortcut::ZoomFit,
        "Ver todo",
        "Fit in view",
        &["Shift+Z"],
    ),
    camera("camera-1", 1, "Cámara 1", "Camera 1", &["1"]),
    camera("camera-2", 2, "Cámara 2", "Camera 2", &["2"]),
    camera("camera-3", 3, "Cámara 3", "Camera 3", &["3"]),
    camera("camera-4", 4, "Cámara 4", "Camera 4", &["4"]),
    camera("camera-5", 5, "Cámara 5", "Camera 5", &["5"]),
    camera("camera-6", 6, "Cámara 6", "Camera 6", &["6"]),
    camera("camera-7", 7, "Cámara 7", "Camera 7", &["7"]),
    camera("camera-8", 8, "Cámara 8", "Camera 8", &["8"]),
    camera("camera-9", 9, "Cámara 9", "Camera 9", &["9"]),
    action(
        "clip-here",
        Shortcut::Clip(Step::Here),
        "Elegir el clip del cursor",
        "Select the clip at the playhead",
        &["Enter"],
    ),
    action(
        "previous-clip",
        Shortcut::Clip(Step::Previous),
        "Elegir el clip anterior",
        "Select the previous clip",
        &["Alt+ArrowLeft"],
    ),
    action(
        "next-clip",
        Shortcut::Clip(Step::Next),
        "Elegir el clip siguiente",
        "Select the next clip",
        &["Alt+ArrowRight"],
    ),
    action(
        "clip-above",
        Shortcut::Clip(Step::Above),
        "Elegir el clip de la pista de arriba",
        "Select the clip on the track above",
        &["Alt+ArrowUp"],
    ),
    action(
        "clip-below",
        Shortcut::Clip(Step::Below),
        "Elegir el clip de la pista de abajo",
        "Select the clip on the track below",
        &["Alt+ArrowDown"],
    ),
    action(
        "paste-settings",
        Shortcut::PasteSettings,
        "Pegar ajustes",
        "Paste settings",
        &["Ctrl+Alt+V"],
    ),
    action(
        "lift",
        Shortcut::Lift,
        "Levantar entre las marcas",
        "Lift between the marks",
        &[";"],
    ),
    action(
        "extract",
        Shortcut::Extract,
        "Extraer entre las marcas",
        "Extract between the marks",
        &["'"],
    ),
    action(
        "match-frame",
        Shortcut::MatchFrame,
        "Buscar en el origen o en el montaje",
        "Find in the source or in the edit",
        &["F"],
    ),
    action(
        "freeze",
        Shortcut::Freeze,
        "Congelar la imagen del cursor",
        "Freeze the picture at the playhead",
        &["Shift+F"],
    ),
    action(
        "group",
        Shortcut::Group,
        "Agrupar o desagrupar",
        "Group or ungroup",
        &["Ctrl+G"],
    ),
];

impl Shortcut {
    const fn repeats(self) -> bool {
        matches!(
            self,
            Self::Back
                | Self::Frames(_)
                | Self::PreviousEdit
                | Self::NextEdit
                | Self::Undo
                | Self::Redo
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::Clip(_)
        )
    }
}

impl Action {
    pub(crate) const fn name(&self, language: Language) -> &'static str {
        language.pick(self.spanish, self.english)
    }
}

fn pressed(event: &Event) -> Option<(Modifiers, String)> {
    let Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let name = match key {
        Key::Named(
            Named::Shift
            | Named::Control
            | Named::Alt
            | Named::AltGraph
            | Named::Super
            | Named::Meta
            | Named::CapsLock
            | Named::Tab,
        )
        | Key::Unidentified => return None,
        Key::Named(named) => format!("{named:?}"),
        Key::Character(text) => text.to_uppercase(),
    };
    Some((*modifiers, name))
}

fn combination(modifiers: Modifiers, name: &str) -> String {
    let held = [
        (modifiers.command(), "Ctrl+"),
        (modifiers.alt(), "Alt+"),
        (modifiers.shift(), "Shift+"),
    ];
    let mut text: String = held
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect();
    text.push_str(name);
    text
}

pub(crate) fn is_dismissed(event: &Event) -> bool {
    pressed(event).is_some_and(|(_, name)| name == ESCAPE)
}

fn readable(combination: &str, language: Language) -> String {
    let command = if cfg!(target_os = "macos") {
        "Cmd+"
    } else {
        "Ctrl+"
    };
    [
        ("Ctrl+", command),
        ("Shift+", language.pick("Mayús+", "Shift+")),
        ("ArrowLeft", "←"),
        ("ArrowRight", "→"),
        ("ArrowUp", "↑"),
        ("ArrowDown", "↓"),
        ("Space", language.pick("Espacio", "Space")),
        ("Delete", language.pick("Supr", "Del")),
        ("Backspace", language.pick("Retroceso", "Backspace")),
        ("Home", language.pick("Inicio", "Home")),
        ("End", language.pick("Fin", "End")),
        ("Enter", language.pick("Intro", "Enter")),
    ]
    .into_iter()
    .fold(combination.to_owned(), |text, (from, to)| {
        text.replace(from, to)
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Keys {
    custom: BTreeMap<String, String>,
}

impl Keys {
    pub(crate) const fn new(custom: BTreeMap<String, String>) -> Self {
        Self { custom }
    }

    pub(crate) fn custom(&self) -> BTreeMap<String, String> {
        self.custom.clone()
    }

    fn is_free(&self, combination: &str) -> bool {
        self.custom.values().all(|taken| taken != combination)
    }

    fn combination_of(&self, action: &Action) -> Option<&str> {
        match self.custom.get(action.id) {
            Some(custom) => Some(custom),
            None => action
                .usual
                .iter()
                .copied()
                .find(|usual| self.is_free(usual)),
        }
    }

    fn find(&self, combination: &str) -> Option<Shortcut> {
        let has = |action: &&Action| match self.custom.get(action.id) {
            Some(custom) => custom == combination,
            None => action.usual.contains(&combination) && self.is_free(combination),
        };
        ACTIONS.iter().find(has).map(|action| action.shortcut)
    }

    pub(crate) fn shortcut(&self, event: &Event) -> Option<Shortcut> {
        let (modifiers, name) = pressed(event)?;
        if name == ESCAPE {
            return Some(Shortcut::Dismiss);
        }
        let found = self.find(&combination(modifiers, &name)).or_else(|| {
            let without_shift = modifiers - Modifiers::SHIFT;
            self.find(&combination(without_shift, &name))
        });
        let is_held = matches!(event, Event::KeyPressed { repeat: true, .. });
        found.filter(|shortcut| !is_held || shortcut.repeats())
    }

    pub(crate) fn assign(&mut self, id: &str, event: &Event) -> bool {
        let Some((modifiers, name)) = pressed(event) else {
            return false;
        };
        let chosen = combination(modifiers, &name);
        self.custom.retain(|_, taken| *taken != chosen);
        self.custom.insert(id.into(), chosen);
        true
    }

    pub(crate) fn label(&self, action: &Action, language: Language) -> String {
        self.combination_of(action)
            .map_or_else(|| "—".into(), |found| readable(found, language))
    }

    pub(crate) fn label_of(&self, shortcut: Shortcut, language: Language) -> String {
        ACTIONS
            .iter()
            .find(|action| action.shortcut == shortcut)
            .and_then(|action| self.combination_of(action))
            .map_or_else(String::new, |found| readable(found, language))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::Location;
    use iced::keyboard::key::{NativeCode, Physical};
    use std::collections::HashSet;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: Physical::Unidentified(NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    fn letter(letter: &str, modifiers: Modifiers) -> Event {
        press(Key::Character(letter.into()), modifiers)
    }

    #[test]
    fn the_usual_shortcuts_are_unique_and_work() {
        let usual: Vec<_> = ACTIONS.iter().flat_map(|action| action.usual).collect();
        let ids: HashSet<_> = ACTIONS.iter().map(|action| action.id).collect();
        assert_eq!(usual.iter().collect::<HashSet<_>>().len(), usual.len());
        assert_eq!(ids.len(), ACTIONS.len());
        let keys = Keys::default();
        let held = Modifiers::COMMAND | Modifiers::SHIFT;
        let arrow = Key::Named(Named::ArrowLeft);
        for (event, expected) in [
            (letter("k", Modifiers::empty()), Some(Shortcut::Pause)),
            (letter("k", Modifiers::COMMAND), Some(Shortcut::Split)),
            (letter("K", held), Some(Shortcut::SplitAll)),
            (letter("K", Modifiers::SHIFT), Some(Shortcut::Pause)),
            (letter("p", Modifiers::empty()), None),
            (letter("1", Modifiers::empty()), Some(Shortcut::Camera(1))),
            (letter("9", Modifiers::empty()), Some(Shortcut::Camera(9))),
            (letter("m", Modifiers::COMMAND), None),
            (
                press(arrow.clone(), Modifiers::empty()),
                Some(Shortcut::Frames(-1)),
            ),
            (press(arrow, Modifiers::SHIFT), Some(Shortcut::Frames(-10))),
            (
                press(Key::Named(Named::Escape), Modifiers::empty()),
                Some(Shortcut::Dismiss),
            ),
        ] {
            assert_eq!(keys.shortcut(&event), expected, "{event:?}");
        }
    }

    #[test]
    fn a_held_key_repeats_moves_but_never_an_edit() {
        let keys = Keys::default();
        let held = |mut event: Event| {
            if let Event::KeyPressed { repeat, .. } = &mut event {
                *repeat = true;
            }
            keys.shortcut(&event)
        };
        for (name, modifiers) in [
            ("q", Modifiers::empty()),
            ("w", Modifiers::empty()),
            ("m", Modifiers::empty()),
            ("k", Modifiers::COMMAND),
            ("v", Modifiers::COMMAND),
            ("d", Modifiers::COMMAND),
            (",", Modifiers::empty()),
        ] {
            assert_eq!(held(letter(name, modifiers)), None, "{name}");
        }
        let arrow = press(Key::Named(Named::ArrowLeft), Modifiers::empty());
        assert_eq!(held(arrow), Some(Shortcut::Frames(-1)));
        let undo = letter("z", Modifiers::COMMAND);
        assert_eq!(held(undo), Some(Shortcut::Undo));
    }

    #[test]
    fn a_number_typed_in_a_text_field_does_not_reach_the_shortcuts() {
        let input: iced::Element<'_, String> = iced::widget::text_input("", "")
            .on_input(|text| text)
            .into();
        let mut screen = iced_test::simulator(input);
        let mut typed = letter("2", Modifiers::empty());
        if let Event::KeyPressed { text, .. } = &mut typed {
            *text = Some("2".into());
        }
        let number = iced::Event::Keyboard(typed);
        let ignored = [iced::event::Status::Ignored];
        assert_eq!(screen.simulate([number.clone()]), ignored);
        screen.point_at(iced::Point::new(10.0, 10.0));
        let _ = screen.simulate(iced_test::simulator::click());
        assert_ne!(screen.simulate([number]), ignored);
    }

    #[test]
    fn a_custom_shortcut_replaces_the_usual_one_and_is_taken_from_others() {
        let mut keys = Keys::default();
        let k = letter("k", Modifiers::empty());
        assert!(keys.assign("split", &k));
        assert_eq!(keys.shortcut(&k), Some(Shortcut::Split));
        assert_eq!(keys.shortcut(&letter("k", Modifiers::COMMAND)), None);
        assert_eq!(keys.label_of(Shortcut::Pause, Language::Spanish), "");
        assert!(keys.assign("pause", &k));
        assert_eq!(keys.shortcut(&k), Some(Shortcut::Pause));
        let split = keys.label_of(Shortcut::Split, Language::English);
        assert_eq!(split, readable("Ctrl+K", Language::English));
        assert!(!keys.assign("split", &press(Key::Named(Named::Shift), Modifiers::SHIFT)));
        assert_eq!(Keys::new(keys.custom()), keys);
    }
}
