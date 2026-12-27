mod assembly;
mod montage;
mod pace;
mod pictures;

use super::*;
use crate::focus::testing::{Screen, Seen, pressed, released};
use async_trait::async_trait;
use contract_tests::FakeServices;
use contracts::{
    BoxStream, DownloadDto, FormatDto, LanguageDto, SetupError, SetupService, TimelineService,
};
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::mouse;
use iced_test::futures::futures::StreamExt;
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::{Action, task};
use std::sync::Mutex;
use video_surface::{GpuHandle, SurfaceFrame, SurfaceSample};

const TAB: Key = Key::Named(Named::Tab);
const ENTER: Key = Key::Named(Named::Enter);
const SPACE: Key = Key::Named(Named::Space);
const ESCAPE: Key = Key::Named(Named::Escape);

struct Dark;

impl VideoSurface for Dark {
    fn attach(&self, _: GpuHandle) {}

    fn latest_frame(&self) -> Option<SurfaceFrame> {
        None
    }

    fn watch_colors(&self, _: bool) {}

    fn latest_sample(&self) -> Option<Arc<SurfaceSample>> {
        None
    }
}

struct Settings(Mutex<SetupDto>);

#[async_trait]
impl SetupService for Settings {
    fn current(&self) -> SetupDto {
        self.0.lock().unwrap().clone()
    }

    fn save(&self, setup: SetupDto) -> std::result::Result<(), SetupError> {
        *self.0.lock().unwrap() = setup;
        Ok(())
    }

    fn restart(&self) -> std::result::Result<(), SetupError> {
        Ok(())
    }

    fn speech_model_bytes(&self) -> u64 {
        1
    }

    fn download_speech_model(&self, _: String) -> BoxStream<DownloadDto> {
        Box::pin(futures_util::stream::pending())
    }

    async fn newer_version(&self) -> Option<String> {
        None
    }

    fn show_newer_version(&self) {}
}

struct Person {
    app: App,
    screen: Screen,
    services: Arc<FakeServices>,
    asked_for_files: bool,
    asked_where: bool,
}

impl Person {
    fn new() -> Self {
        let services = Arc::new(FakeServices::default());
        Self::using(Arc::clone(&services) as SharedServices, services)
    }

    fn using(shared: SharedServices, services: Arc<FakeServices>) -> Self {
        let setup = Settings(Mutex::new(SetupDto {
            language: LanguageDto::Spanish,
            data_folder: "projects".into(),
            speech_model: Some("model".into()),
            ollama_url: "http://localhost".into(),
            panels: Vec::new(),
            theme: ThemeDto::Dark,
            shortcuts: std::collections::BTreeMap::new(),
            announce_versions: false,
            light_copies_gb: 20,
        }));
        let (app, task) = App::new(shared, Arc::new(Dark), Arc::new(setup), false);
        let mut person = Self {
            app,
            screen: Screen::new(WINDOW),
            services,
            asked_for_files: false,
            asked_where: false,
        };
        person.finish(task);
        person
    }

    fn finish(&mut self, task: Task<Message>) {
        let Some(mut actions) = task::into_stream(task) else {
            return;
        };
        while let Some(action) = block_on(actions.next()) {
            match action {
                Action::Output(message) => self.tell(message),
                Action::Widget(mut operation) => {
                    self.screen.operate(self.app.view(), &mut *operation);
                }
                _ => {}
            }
        }
    }

    fn tell(&mut self, message: Message) {
        match message {
            Message::Editor(editor::Message::ChooseFiles) => self.asked_for_files = true,
            Message::Editor(editor::Message::ChooseExport) => self.asked_where = true,
            message => {
                let task = self.app.update(message);
                self.finish(task);
            }
        }
    }

    fn send(&mut self, event: Event) {
        let events = std::slice::from_ref(&event);
        let (messages, statuses) = self.screen.send(self.app.view(), events);
        for message in messages {
            self.tell(message);
        }
        if let Some(message) = listen(event, statuses[0], window::Id::unique()) {
            self.tell(message);
        }
        let editor = self.app.editor.as_ref();
        if editor.is_some_and(Editor::needs_frame) {
            self.tell(Message::Frame);
        }
    }

    fn hold(&mut self, key: Key, modifiers: Modifiers) {
        self.send(pressed(key.clone(), modifiers));
        self.send(released(key, modifiers));
    }

    fn press(&mut self, key: Key) {
        self.hold(key, Modifiers::empty());
    }

    fn write(&mut self, words: &str) {
        for letter in words.chars() {
            let key = match letter {
                ' ' => SPACE,
                letter => Key::Character(letter.to_string().into()),
            };
            self.press(key);
        }
    }

    fn look(&mut self) -> Seen {
        self.screen.send(self.app.view(), &[]);
        self.screen.look(self.app.view())
    }

    fn tab_until(&mut self, wanted: &str, found: impl Fn(&Seen) -> bool) {
        let mut passed = Vec::new();
        for _ in 0..400 {
            self.press(TAB);
            let seen = self.look();
            if found(&seen) {
                return;
            }
            passed.push(seen.label());
        }
        panic!("{wanted} is not reachable, only {passed:?}");
    }

    fn tab_to(&mut self, label: &str) {
        self.tab_until(label, |seen| seen.label() == label);
    }

    fn editor(&self) -> &Editor {
        self.app.editor.as_ref().unwrap()
    }

    fn is_playing(&self) -> bool {
        self.services.studio.playback.lock().unwrap().playing
    }

    fn clips(&self) -> usize {
        self.editor().clip_count()
    }
}

#[test]
fn a_video_is_made_and_exported_with_the_keyboard_only() {
    let mut person = Person::new();
    person.tab_until("the name", |seen| seen.in_field);
    person.write("mi viaje");
    assert!(person.app.editor.is_none());
    person.tab_to("Crear");
    person.press(ENTER);
    assert!(person.look().shows("mi viaje"));
    assert_eq!(person.look().focused(), None);

    person.tab_to("Importar");
    person.press(SPACE);
    assert!(std::mem::take(&mut person.asked_for_files));
    assert!(!person.is_playing());
    let files = vec![PathBuf::from("playa.mp4")];
    person.tell(Message::Editor(editor::Message::FilesChosen(files)));
    assert!(person.look().shows("playa.mp4"));

    person.tab_until("the request", |seen| seen.in_field);
    person.write("un resumen k");
    person.tab_to("Generar borrador");
    person.press(ENTER);
    let briefs = person.services.studio.briefs.lock().unwrap().clone();
    assert_eq!(briefs, ["un resumen k"]);
    assert!(!person.is_playing());

    let area = person.timeline_area();
    person.tab_until("the timeline", |seen| seen.focused() == Some(area));
    for _ in 0..3 {
        person.press(Key::Named(Named::ArrowRight));
    }
    person.press(ENTER);
    person.hold(Key::Named(Named::F10), Modifiers::SHIFT);
    assert_eq!(person.look().label(), "Dividir el clip aquí");
    person.press(ESCAPE);
    assert_eq!(person.look().focused(), Some(area));
    person.press(Key::Named(Named::ContextMenu));
    person.press(ENTER);
    assert_eq!(person.clips(), 2);
    assert_eq!(person.look().focused(), Some(area));
    person.press(SPACE);
    assert!(person.is_playing());
    person.press(SPACE);

    person.tab_to("Exportar");
    person.press(ENTER);
    person.tab_to("1:1");
    person.press(SPACE);
    person.tab_to("Guardar como…");
    person.press(ENTER);
    assert!(person.asked_where);
    let path = Some(PathBuf::from("viaje.mp4"));
    person.tell(Message::Editor(editor::Message::ExportChosen(path)));
    let exports = person.services.studio.exports.lock().unwrap().clone();
    assert_eq!(exports.len(), 1);
    assert!(exports[0].formats.contains(&FormatDto::Square));
    assert!(person.look().shows("viaje.mp4"));
}

#[test]
fn a_video_is_exported_for_a_platform_rated_and_given_a_text_with_the_keyboard() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    person.tab_to("Exportar");
    person.press(ENTER);
    person.tab_to("LinkedIn");
    person.press(SPACE);
    person.tab_to("Guardar como…");
    let path = Some(PathBuf::from("demo.mp4"));
    person.tell(Message::Editor(editor::Message::ExportChosen(path)));
    let wanted = person.services.studio.exports.lock().unwrap()[0].clone();
    assert_eq!(wanted.platform, Some(contracts::PlatformDto::LinkedIn));
    assert_eq!(wanted.formats, [FormatDto::Square]);

    person.tab_to("Me gusta");
    person.press(ENTER);
    let rating = person.services.studio.examples.lock().unwrap()[0].rating;
    assert_eq!(rating, Some(contracts::RatingDto::Liked));

    person.tab_to("Escribir texto con IA");
    person.press(ENTER);
    let posts = person.services.studio.posts.lock().unwrap().clone();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].platform, contracts::PlatformDto::LinkedIn);
}

#[test]
fn a_video_too_long_for_a_platform_is_told_and_can_still_be_exported() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let mut long = block_on(person.services.snapshot(person.services.project));
    let timeline = Arc::make_mut(long.as_mut().unwrap());
    timeline.duration_ticks = 200 * contracts::TICKS_PER_SECOND;
    person.tell(Message::Editor(editor::Message::Loaded(long)));
    person.tab_to("Exportar");
    person.press(ENTER);
    person.tab_to("Instagram Reels");
    person.press(SPACE);
    assert!(person.look().shows("más de 3 minutos"));
    person.tab_to("Guardar como…");
    person.press(ENTER);
    assert!(person.asked_where);
}

#[test]
fn escape_closes_the_ai_window_and_the_export_options() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    person.tab_to("Cambiar IA");
    person.press(ENTER);
    assert!(person.app.choosing_ai);
    for _ in 0..40 {
        person.press(TAB);
        assert_ne!(person.look().label(), "Importar");
    }
    person.press(ESCAPE);
    assert!(!person.app.choosing_ai);
    assert_eq!(person.look().label(), "Cambiar IA");
    person.tab_to("Exportar");
    person.press(ENTER);
    person.press(TAB);
    assert_ne!(person.look().label(), "Exportar");
    person.press(ESCAPE);
    assert!(!person.look().shows("Guardar como…"));
    assert_eq!(person.look().label(), "Exportar");
}

#[test]
fn a_click_on_a_button_leaves_space_to_the_player() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    person.tab_to("Imán (S)");
    let place = person.look().focused().unwrap().center();
    person.screen.cursor = mouse::Cursor::Available(place);
    for event in [
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::ButtonReleased(mouse::Button::Left),
    ] {
        person.send(Event::Mouse(event));
    }
    person.press(SPACE);
    assert!(person.is_playing());
}

#[test]
fn a_shortcut_can_be_changed_to_space_with_the_keyboard() {
    let mut person = Person::new();
    person.tab_to("Tu perfil");
    for tab in ["Ejemplos", "Ajustes de IA", "Atajos"] {
        person.press(Key::Named(Named::ArrowRight));
        assert_eq!(person.look().label(), tab);
    }
    assert_eq!(person.app.tab, Tab::Shortcuts);
    person.tab_to("L");
    person.press(ENTER);
    person.press(SPACE);
    let custom = person.app.shortcuts.keys.custom();
    assert_eq!(custom.get("play").map(String::as_str), Some("Space"));
}

#[test]
fn track_switches_and_their_menu_work_with_the_keyboard() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let area = person.timeline_area();
    person.tab_until("the timeline", |seen| seen.focused() == Some(area));
    person.press(TAB);
    person.press(Key::Named(Named::ContextMenu));
    assert_eq!(person.look().label(), "Bloquear pista");
}

impl Person {
    fn timeline_area(&mut self) -> iced::Rectangle {
        struct Lanes(Option<iced::Rectangle>);
        impl iced::advanced::widget::Operation for Lanes {
            fn traverse(
                &mut self,
                operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation),
            ) {
                operate(self);
            }

            fn scrollable(
                &mut self,
                id: Option<&iced::widget::Id>,
                bounds: iced::Rectangle,
                _: iced::Rectangle,
                _: iced::Vector,
                _: &mut dyn iced::advanced::widget::operation::Scrollable,
            ) {
                if id == Some(&crate::lanes::SCROLL) {
                    self.0 = Some(bounds);
                }
            }
        }
        let mut lanes = Lanes(None);
        self.screen.operate(self.app.view(), &mut lanes);
        lanes.0.unwrap()
    }
}

#[test]
fn a_nested_clip_is_left_with_the_keyboard_and_escape_keeps_it_open() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let whole = Arc::new(crate::nested::tests::nested_timeline());
    let holder = whole.tracks[0].clips[0].id;
    let loaded = editor::Message::Loaded(Ok(whole));
    person.tell(Message::Editor(loaded));
    let open = editor::Message::Chosen(crate::menu::Choice::Open(holder));
    person.tell(Message::Editor(open));
    assert!(person.look().shows("Dentro de Anidado 1"));
    person.hold(Key::Character("a".into()), Modifiers::COMMAND);
    person.press(ESCAPE);
    person.press(ESCAPE);
    assert!(person.look().shows("Dentro de Anidado 1"));
    person.tab_to("← Volver");
    person.press(ENTER);
    assert!(!person.look().shows("Dentro de Anidado 1"));
    assert_eq!(person.clips(), 1);
    person.press(SPACE);
    assert_eq!(person.clips(), 1);
}

#[test]
fn the_options_of_a_project_are_chosen_and_restored_with_the_keyboard() {
    use contracts::{PickedByDto, StartSetDto, ToolViewDto};
    let mut person = Person::new();
    let view = || ToolViewDto::of(StartSetDto::Basic, PickedByDto::Start);
    person.services.studio.tools.lock().unwrap().view = view();
    person.tab_to("Demo");
    person.press(ENTER);
    assert!(!person.look().shows("+ Pista audio"));
    person.tab_to("Más opciones…");
    person.press(ENTER);
    assert!(person.look().shows("Opciones de partida: Básico."));
    person.tab_to("Todo");
    person.press(ENTER);
    let saved = |person: &Person| person.services.studio.tools.lock().unwrap().view.clone();
    assert_eq!(saved(&person).start, StartSetDto::All);
    person.tab_to("Restaurar");
    person.press(ENTER);
    assert_eq!(saved(&person), view());
    person.press(ESCAPE);
    assert!(!person.look().shows("Opciones de edición"));
}

#[test]
fn pauses_are_counted_before_they_are_removed_and_escape_keeps_them() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let find = || Message::Editor(editor::Message::Chosen(crate::menu::Choice::FindPauses));
    person.tell(find());
    let both = "Muletillas: 1 (eh ×1) · silencios largos: 1 · se quitan 1,5 s";
    assert!(person.look().shows(both));
    person.press(ESCAPE);
    assert!(!person.look().shows(both));
    assert_eq!(person.services.studio.cleaned.lock().unwrap().len(), 0);

    person.tell(find());
    person.tab_to("Silencios largos");
    person.press(ENTER);
    let fillers = "Muletillas: 1 (eh ×1) · silencios largos: 0 · se quitan 0,5 s";
    assert!(person.look().shows(fillers));
    person.tab_to("Quitar y cerrar huecos");
    person.press(ENTER);
    assert!(!person.look().shows(fillers));
    let cleaned = person.services.studio.cleaned.lock().unwrap().clone();
    let pauses = contracts::PausesDto {
        fillers: true,
        silences: false,
    };
    assert_eq!(cleaned, [(0, pauses)]);
}

#[test]
fn the_options_that_the_assistant_picks_after_a_draft_are_told_once() {
    use contracts::{JobKind, JobOutcome, PickedByDto, StartSetDto, ToolViewDto, option};
    let mut person = Person::new();
    let view = |start, picked| ToolViewDto::of(start, picked);
    person.services.studio.tools.lock().unwrap().view =
        view(StartSetDto::Basic, PickedByDto::Start);
    person.tab_to("Demo");
    person.press(ENTER);
    let draft = contracts::JobStatusDto {
        id: person.services.job,
        kind: JobKind::Draft,
        state: contracts::JobState::Succeeded {
            outcome: JobOutcome::TimelineEdited {
                revision: 1,
                summary: "Borrador listo".into(),
            },
        },
    };
    {
        let mut tools = person.services.studio.tools.lock().unwrap();
        tools.view = view(StartSetDto::Social, PickedByDto::Rule);
        let mut suggested = view(StartSetDto::Cinema, PickedByDto::Assistant);
        suggested.reason = "Es un tráiler.".into();
        tools.suggested = Some(suggested);
    }
    let finished = editor::Message::JobChanged(draft.clone());
    person.tell(Message::Editor(finished));
    assert!(person.look().shows("Borrador listo"));
    assert!(
        person
            .look()
            .shows("La IA ha elegido: Cine. Es un tráiler.")
    );
    assert!(!person.look().shows("Elegidas por tu petición"));

    let mut mine = view(StartSetDto::Basic, PickedByDto::Start);
    mine.pin(option("color.lut").unwrap(), true);
    person.services.studio.tools.lock().unwrap().view = mine;
    person.tell(Message::Editor(editor::Message::JobChanged(draft)));
    let told = person.look().times("La IA ha elegido");
    assert_eq!(told, 1);
}

#[test]
fn the_brand_of_a_video_can_be_removed_after_emptying_the_kit() {
    use contracts::{BrandService, PickedByDto, StartSetDto, TimelineService, ToolViewDto};
    let mut person = Person::new();
    person.services.studio.tools.lock().unwrap().view =
        ToolViewDto::of(StartSetDto::Basic, PickedByDto::Start);
    assert!(block_on(person.services.brand()).unwrap().is_empty());
    person.tab_to("Demo");
    person.press(ENTER);
    assert!(!person.look().shows("Quitar"));
    let project = person.services.project;
    let shown = block_on(person.services.snapshot(project)).unwrap();
    let branded = contracts::TimelineDto {
        has_brand_clips: true,
        ..(*shown).clone()
    };
    let loaded = editor::Message::Loaded(Ok(Arc::new(branded)));
    person.tell(Message::Editor(loaded));
    person.tab_to("Quitar");
    person.press(ENTER);
    let shown = block_on(person.services.snapshot(project)).unwrap();
    assert!(!shown.is_branded);
}

mod formats;
