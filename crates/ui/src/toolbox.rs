use crate::SharedServices;
use crate::editor;
use crate::focus::{self, button, choices};
use crate::menu::Actions;
use crate::style;
use crate::texts::Language;
use crate::timeline::Spot;
use contracts::{
    Area, ClipType, PickedByDto, Result, StartSetDto, ToolDefaultsDto, ToolOption, ToolViewDto,
    Words, option, options,
};
use iced::widget::{
    Column, Row, column, container, mouse_area, opaque, row, scrollable, space, stack, text,
    text_input,
};
use iced::{Center, Element, Fill, Task};
use std::sync::Arc;
use uuid::Uuid;

const WIDTH: f32 = 760.0;
const MARGIN: f32 = 32.0;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<(ToolViewDto, ToolDefaultsDto)>),
    Suggested,
    Opened(Spot),
    Closed,
    Typed(String),
    Pinned(&'static str, bool),
    SetChosen(StartSetDto),
    OwnChosen,
    Restored,
    OwnSaved,
    DefaultChosen(StartSetDto),
    OwnDefaultChosen,
    Revealed(&'static str),
    Saved(Result<()>),
}

#[derive(Clone, Debug)]
pub(crate) struct Visible {
    view: ToolViewDto,
    revealed: Vec<&'static str>,
}

#[derive(Default)]
pub(crate) struct Toolbox {
    visible: Visible,
    holder: Option<Uuid>,
    defaults: ToolDefaultsDto,
    spot: Option<Spot>,
    search: String,
    told: Option<ToolViewDto>,
    is_suggesting: bool,
    is_saving: bool,
    is_changed: bool,
}

pub(crate) struct Room<'a> {
    pub(crate) actions: Actions,
    pub(crate) clip: Option<ClipType>,
    pub(crate) language: Language,
    pub(crate) toolbox: &'a Toolbox,
}

impl Default for Visible {
    fn default() -> Self {
        Self {
            view: ToolViewDto::of(StartSetDto::All, PickedByDto::User),
            revealed: Vec::new(),
        }
    }
}

impl Visible {
    #[cfg(test)]
    pub(crate) const fn of(view: ToolViewDto) -> Self {
        Self {
            view,
            revealed: Vec::new(),
        }
    }

    pub(crate) fn shows(&self, id: &str) -> bool {
        self.view.shows(id) || self.is_revealed(id)
    }

    pub(crate) fn is_revealed(&self, id: &str) -> bool {
        self.revealed.contains(&id)
    }
}

impl Toolbox {
    pub(crate) fn load(services: &SharedServices, project: Uuid) -> Task<Message> {
        let services = Arc::clone(services);
        let load = async move {
            let view = services.tool_view(project).await?;
            Ok((view, services.tool_defaults().await?))
        };
        Task::perform(load, Message::Loaded)
    }

    pub(crate) const fn spot(&self) -> Option<Spot> {
        self.spot
    }

    pub(crate) fn close(&mut self) {
        self.spot = None;
    }

    pub(crate) fn shows(&self, id: &str) -> bool {
        self.visible.view.shows(id)
    }

    pub(crate) const fn visible(&self) -> &Visible {
        &self.visible
    }

    pub(crate) fn visible_on(&mut self, clip: Uuid) -> Visible {
        if self.holder != Some(clip) {
            self.holder = Some(clip);
            self.visible.revealed.clear();
        }
        self.visible.clone()
    }

    pub(crate) fn suggest(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        self.is_suggesting = true;
        let services = Arc::clone(services);
        Task::perform(
            async move { services.suggest_tools(project).await },
            |suggested| {
                if let Err(error) = suggested {
                    tracing::debug!(%error, "the options already chosen are kept");
                }
                Message::Suggested
            },
        )
    }

    pub(crate) fn is_chosen_by_hand(&self) -> bool {
        self.visible.view.picked == PickedByDto::User
    }

    pub(crate) fn picked_for_the_user(&mut self, loaded: &ToolViewDto) -> bool {
        if self.is_suggesting {
            return false;
        }
        let before = self.told.replace(loaded.clone());
        before.is_some_and(|before| before != *loaded)
            && matches!(loaded.picked, PickedByDto::Assistant | PickedByDto::Rule)
    }

    pub(crate) fn update(
        &mut self,
        message: Message,
        services: &SharedServices,
        project: Uuid,
    ) -> Task<Message> {
        match message {
            Message::Loaded(Ok((view, defaults))) => {
                self.visible.view = view;
                self.defaults = defaults;
            }
            Message::Opened(spot) => {
                self.search.clear();
                self.spot = Some(spot);
            }
            Message::Closed => self.close(),
            Message::Typed(search) => self.search = search,
            Message::Revealed(id) => {
                self.close();
                self.visible.revealed.push(id);
            }
            Message::Pinned(id, visible) => {
                if let Some(option) = option(id) {
                    self.visible.view.pin(option, visible);
                    return self.changed(services, project);
                }
            }
            Message::SetChosen(start) => {
                self.visible.view = ToolViewDto::of(start, PickedByDto::User);
                return self.changed(services, project);
            }
            Message::OwnChosen => {
                if let Some(own) = &self.defaults.own {
                    self.visible.view = ToolViewDto {
                        picked: PickedByDto::User,
                        ..own.clone()
                    };
                    return self.changed(services, project);
                }
            }
            Message::Restored => {
                self.visible.view = self.defaults.view();
                return self.changed(services, project);
            }
            Message::OwnSaved => {
                self.defaults.own = Some(self.visible.view.clone());
                return self.changed(services, project);
            }
            Message::DefaultChosen(start) => {
                self.defaults.start = start;
                self.defaults.uses_own = false;
                return self.changed(services, project);
            }
            Message::OwnDefaultChosen => {
                self.defaults.uses_own = self.defaults.own.is_some();
                return self.changed(services, project);
            }
            Message::Saved(_) => {
                self.is_saving = false;
                if self.is_changed {
                    return self.changed(services, project);
                }
            }
            Message::Suggested => {
                self.is_suggesting = false;
                if !self.is_chosen_by_hand() {
                    return Self::load(services, project);
                }
            }
            Message::Loaded(Err(_)) => {}
        }
        Task::none()
    }

    fn changed(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        self.is_changed = self.is_saving;
        if self.is_saving {
            return Task::none();
        }
        self.is_saving = true;
        let services = Arc::clone(services);
        let (view, defaults) = (self.visible.view.clone(), self.defaults.clone());
        let save = async move {
            services.save_tool_view(project, view).await?;
            services.save_tool_defaults(defaults).await
        };
        Task::perform(save, Message::Saved)
    }

    fn is_exactly(&self, start: StartSetDto) -> bool {
        let view = &self.visible.view;
        view.start == start && view.shown.is_empty() && view.hidden.is_empty()
    }

    fn sets(&self, language: Language) -> Element<'_, editor::Message> {
        let own = self.defaults.own.as_ref();
        let is_own = own.is_some_and(|own| {
            let view = &self.visible.view;
            (own.start, &own.shown, &own.hidden) == (view.start, &view.shown, &view.hidden)
        });
        let mut here = Row::new().spacing(6).align_y(Center);
        let mut new = Row::new().spacing(6).align_y(Center);
        for start in StartSetDto::ALL {
            let name = words(start.name(), language);
            let active = !is_own && self.is_exactly(start);
            here = here.push(toggle(name, active, Message::SetChosen(start)));
            let active = !self.defaults.uses_own && self.defaults.start == start;
            new = new.push(toggle(name, active, Message::DefaultChosen(start)));
        }
        if own.is_some() {
            let name = language.pick("Mi conjunto", "My set");
            here = here.push(toggle(name, is_own, Message::OwnChosen));
            let active = self.defaults.uses_own;
            new = new.push(toggle(name, active, Message::OwnDefaultChosen));
        }
        let label = |spanish, english| {
            text(language.pick(spanish, english))
                .size(12)
                .style(style::muted)
        };
        let all = Message::SetChosen(StartSetDto::All);
        column![
            row![
                plain(language.pick("Ver todas", "Show all"), all),
                plain(language.pick("Restaurar", "Restore"), Message::Restored),
                plain(
                    language.pick("Guardar como mi conjunto", "Save as my set"),
                    Message::OwnSaved
                ),
            ]
            .spacing(6),
            label("En este proyecto", "In this project"),
            choices(here.wrap()),
            label("En los proyectos nuevos", "In new projects"),
            choices(new.wrap()),
        ]
        .spacing(6)
        .into()
    }
}

fn words(words: Words, language: Language) -> &'static str {
    words.pick(language.into())
}

fn toggle(label: &str, active: bool, message: Message) -> Element<'_, editor::Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::toggle(active))
        .on_press(editor::Message::Tools(message))
        .into()
}

fn plain(label: &str, message: Message) -> Element<'_, editor::Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::quiet)
        .on_press(editor::Message::Tools(message))
        .into()
}

pub(crate) fn more<'a>(spot: Spot, language: Language) -> Element<'a, editor::Message> {
    plain(more_label(language), Message::Opened(spot))
}

pub(crate) const fn more_label(language: Language) -> &'static str {
    language.pick("Más opciones…", "More options…")
}

fn folded(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

fn matches(option: &ToolOption, area: Area, search: &str) -> bool {
    let known: Vec<_> = [option.name, option.purpose, area.name()]
        .iter()
        .flat_map(|words| [folded(words.spanish), folded(words.english)])
        .collect();
    folded(search)
        .split_whitespace()
        .all(|word| known.iter().any(|text| text.contains(word)))
}

const fn kind(clip: ClipType, language: Language) -> &'static str {
    match clip {
        ClipType::Video => language.pick("vídeo", "video"),
        ClipType::Sound => language.pick("sonido", "sound"),
        ClipType::Title => language.pick("título", "title"),
        ClipType::Caption => language.pick("subtítulo", "caption"),
        ClipType::Adjustment => language.pick("capa de ajuste", "adjustment layer"),
        ClipType::Nested => language.pick("anidado", "nested"),
        ClipType::Shape => language.pick("forma", "shape"),
    }
}

impl<'a> Room<'a> {
    pub(crate) fn over(
        mut self,
        page: Element<'a, editor::Message>,
    ) -> Element<'a, editor::Message> {
        let language = self.language;
        let toolbox = self.toolbox;
        let search = text_input(
            language.pick("Buscar una opción…", "Find an option…"),
            &toolbox.search,
        )
        .on_input(|value| editor::Message::Tools(Message::Typed(value)))
        .size(14);
        let why = toolbox.visible.view.explained(language.into());
        let head = row![
            text(language.pick("Opciones de edición", "Editing options"))
                .size(17)
                .width(Fill),
            plain("✕", Message::Closed),
        ]
        .align_y(Center);
        let content = column![
            head,
            text(why).size(12),
            toolbox.sets(language),
            search,
            scrollable(self.list()).height(Fill),
        ]
        .spacing(10)
        .padding(14);
        let panel = container(content)
            .id(focus::DIALOG)
            .max_width(WIDTH)
            .height(Fill)
            .style(style::menu);
        let outside = mouse_area(space().width(Fill).height(Fill))
            .on_press(editor::Message::Tools(Message::Closed));
        let place = container(opaque(panel)).center_x(Fill).padding(MARGIN);
        stack![page, opaque(outside), place].into()
    }

    fn list(&mut self) -> Element<'a, editor::Message> {
        let language = self.language;
        let mut list = Column::new().spacing(6).padding([0, 12]);
        let mut found = false;
        for area in Area::ALL {
            let own: Vec<_> = options()
                .filter(|option| option.area() == Some(area))
                .filter(|option| matches(option, area, &self.toolbox.search))
                .collect();
            if own.is_empty() {
                continue;
            }
            found = true;
            list = list.push(text(words(area.name(), language)).size(14));
            for option in own {
                list = list.push(self.option(option));
            }
        }
        if !found {
            list = list.push(text(language.pick(
                "No hay ninguna opción con ese nombre.",
                "No option has that name.",
            )));
        }
        list.into()
    }

    fn option(&mut self, option: &'static ToolOption) -> Element<'a, editor::Message> {
        let language = self.language;
        let is_shown = self.toolbox.shows(option.id);
        let mut line = Row::new().spacing(6).align_y(Center);
        match self.actions.remove(option.id) {
            Some(actions) => {
                for (label, choice) in actions {
                    line = line.push(
                        button(text(label).size(12))
                            .padding([4, 8])
                            .style(style::quiet)
                            .on_press_maybe(choice.map(editor::Message::Chosen)),
                    );
                }
            }
            None if self.clip.is_some_and(|clip| option.clips.contains(&clip)) => {
                let open = language.pick("Usar en este clip", "Use on this clip");
                line = line.push(plain(open, Message::Revealed(option.id)));
            }
            None => line = line.push(text(needs(option, language)).size(11).style(style::muted)),
        }
        let pin = if is_shown {
            language.pick("A la vista", "Shown")
        } else {
            language.pick("Oculta", "Hidden")
        };
        row![
            column![
                text(words(option.name, language)).size(13),
                text(words(option.purpose, language))
                    .size(11)
                    .style(style::muted),
            ]
            .width(Fill),
            line.wrap(),
            toggle(pin, is_shown, Message::Pinned(option.id, !is_shown)),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    }
}

fn needs(option: &ToolOption, language: Language) -> String {
    if option.area() == Some(Area::Export) || option.id == "track.meters" {
        let hint = language.pick(
            "Si está a la vista, aparece en la pantalla del proyecto",
            "While it is shown, it appears on the project screen",
        );
        return hint.into();
    }
    if option.clips.is_empty() {
        let hint = language.pick(
            "Clic derecho en una pista o en la regla",
            "Right click on a track or the ruler",
        );
        return hint.into();
    }
    if option.clips.len() == ClipType::ANY.len() {
        return language.pick("Elige un clip", "Choose a clip").into();
    }
    let kinds: Vec<_> = option
        .clips
        .iter()
        .map(|clip| kind(*clip, language))
        .collect();
    let choose = language.pick("Elige un clip de", "Choose a clip of");
    format!("{choose}: {}", kinds.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus::testing::Screen;
    use crate::inspector::Inspected;
    use crate::menu::{self, Choice};
    use crate::nested::tests::{clip, nested_timeline};
    use contracts::{
        BrandKitDto, BrandTemplateDto, CaptionLook, ClipKind, TextStyleDto, TrackDto, TrackType,
    };
    use iced_test::Simulator;

    fn found(id: &str) -> &'static ToolOption {
        option(id).unwrap()
    }

    fn room(toolbox: &Toolbox, clip: Option<ClipType>) -> Simulator<'_, editor::Message> {
        let actions = [("clip.copy", vec![("Copiar", Some(Choice::Copy))])];
        let room = Room {
            actions: actions.into_iter().collect(),
            clip,
            language: Language::Spanish,
            toolbox,
        };
        let page = space().width(Fill).height(Fill).into();
        let size = iced::Size::new(1000.0, 5000.0);
        Simulator::with_size(iced::Settings::default(), size, room.over(page))
    }

    #[test]
    fn an_option_outside_the_timeline_does_not_send_the_user_to_a_track() {
        for id in ["export.post", "export.rating"] {
            let hint = needs(found(id), Language::Spanish);
            assert!(!hint.contains("pista"), "{id}: {hint}");
        }
        let marker = needs(found("timeline.marker"), Language::Spanish);
        assert!(marker.contains("regla"), "{marker}");
    }

    fn searching(search: &str) -> Toolbox {
        Toolbox {
            search: search.into(),
            ..Toolbox::default()
        }
    }

    #[test]
    fn options_are_found_by_name_purpose_or_area_without_accents() {
        let lut = found("color.lut");
        assert!(matches(lut, Area::Color, "LUT"));
        assert!(matches(lut, Area::Color, "cube color"));
        assert!(!matches(lut, Area::Color, "mascara"));
        assert!(matches(found("effect.mask"), Area::Effect, "mascara"));
        assert!(matches(found("clip.copy"), Area::Clip, ""));
    }

    #[test]
    fn an_option_can_be_used_at_once_or_kept_in_sight() {
        let copying = searching("copiar");
        let mut screen = room(&copying, None);
        screen.click("A la vista").unwrap();
        let sent: Vec<_> = screen.into_messages().collect();
        let [editor::Message::Tools(Message::Pinned("clip.copy", false))] = sent[..] else {
            panic!("{sent:?}");
        };
        let masks = searching("elipse");
        let mut screen = room(&masks, Some(ClipType::Video));
        screen.click("Usar en este clip").unwrap();
        let sent: Vec<_> = screen.into_messages().collect();
        assert!(matches!(
            sent[..],
            [editor::Message::Tools(Message::Revealed("effect.mask"))]
        ));
        let none = room(&masks, None).click("Usar en este clip").is_err();
        assert!(none);
    }

    #[test]
    fn restoring_and_seeing_everything_are_always_there() {
        let mut toolbox = searching("nada que exista");
        for option in options() {
            toolbox.visible.view.pin(option, false);
        }
        for label in ["Ver todas", "Restaurar"] {
            let mut screen = room(&toolbox, None);
            screen.click(label).unwrap();
            assert_eq!(screen.into_messages().count(), 1);
        }
    }

    #[test]
    fn a_revealed_option_is_forgotten_with_its_clip() {
        let mut toolbox = Toolbox::default();
        toolbox.visible.view = ToolViewDto::of(StartSetDto::Basic, PickedByDto::User);
        let (one, other) = (Uuid::now_v7(), Uuid::now_v7());
        assert!(!toolbox.visible_on(one).shows("effect.mask"));
        toolbox.visible.revealed.push("effect.mask");
        assert!(toolbox.visible_on(one).shows("effect.mask"));
        assert!(!toolbox.shows("effect.mask"));
        assert!(!toolbox.visible_on(other).shows("effect.mask"));
    }

    #[test]
    fn a_choice_made_for_the_user_is_told_once() {
        let mut toolbox = Toolbox::default();
        let before = ToolViewDto::of(StartSetDto::Cinema, PickedByDto::Rule);
        assert!(!toolbox.picked_for_the_user(&before));
        let picked = ToolViewDto::of(StartSetDto::Social, PickedByDto::Assistant);
        assert!(toolbox.picked_for_the_user(&picked));
        assert!(!toolbox.picked_for_the_user(&picked));
    }

    fn reachable(kind: ClipKind, track: TrackType, option: Option<&'static ToolOption>) -> usize {
        let mut timeline = nested_timeline();
        timeline.tracks.push(TrackDto {
            id: Uuid::now_v7(),
            kind: TrackType::Audio,
            clips: Vec::new(),
            ..timeline.tracks[0].clone()
        });
        let clip = clip(kind, 0, 4);
        let mut view = menu::tests::nothing();
        if let Some(option) = option {
            view.pin(option, true);
        }
        let kit = BrandKitDto {
            templates: vec![BrandTemplateDto {
                name: "Titular".into(),
                style: TextStyleDto::default(),
                captions: CaptionLook::Block,
            }],
            ..BrandKitDto::default()
        };
        let inspected = Inspected::new(track, &clip, &timeline)
            .with_kit(Arc::new(kit))
            .showing(Visible::of(view));
        let mut screen = Screen::new(iced::Size::new(420.0, 2400.0));
        let shown = inspected.view(Language::Spanish, 0, None, Box::leak(Box::default()));
        screen.look(shown).reachable
    }

    #[test]
    fn every_option_can_be_used_on_the_clips_it_names() {
        let id = Uuid::now_v7();
        let media = ClipKind::Asset {
            asset_id: id,
            source_start_ticks: 0,
        };
        let text = String::from("Hola");
        let caption = ClipKind::Caption {
            text: text.clone(),
            style: CaptionLook::Block,
        };
        let nested = ClipKind::Nested {
            sequence: id,
            source_start_ticks: 0,
        };
        let shape = ClipKind::Shape {
            shape: contracts::ShapeDto::new(contracts::ShapeKindDto::Arrow),
        };
        let clips = [
            (ClipType::Video, media.clone(), TrackType::Video),
            (ClipType::Sound, media, TrackType::Audio),
            (ClipType::Title, ClipKind::Title { text }, TrackType::Video),
            (ClipType::Caption, caption, TrackType::Caption),
            (ClipType::Adjustment, ClipKind::Adjustment, TrackType::Video),
            (ClipType::Nested, nested, TrackType::Video),
            (ClipType::Shape, shape, TrackType::Video),
        ];
        for (kind, clip, track) in clips {
            let own = clip.clone();
            let (_, in_menu) = menu::tests::seen(&Visible::default(), |clip| clip.kind = own);
            let before = reachable(clip.clone(), track, None);
            for option in options().filter(|option| option.clips.contains(&kind)) {
                let id = option.id;
                let needs_another = ["clip.keyframes", "effect.curve", "title.text"].contains(&id);
                if in_menu.contains_key(id) || needs_another {
                    continue;
                }
                let after = reachable(clip.clone(), track, Some(option));
                assert!(after > before, "{id} has no control on {kind:?}");
            }
        }
    }
}
