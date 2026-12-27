use super::*;
use application::{Core, Ports};
use contracts::{
    AiConnectionDto, AiModelDto, AiSettingsDto, ClipKind, MediaLibraryService, PlaceMode,
    SettingsService, TrackType,
};
use domain::{
    AiConnections, AiError, AiProvider, Analysis, Asset, AssetId, AssistantTurn, CameraMeter,
    CameraPath, CancelFlag, ChatMessage, ChatRequest, ColorStepId, Comparison, Connection, Content,
    Dictation, ExportRequest, Face, FaceFinder, FontReader, Graphics, LightCopies, LogLine,
    Machine, MediaAnalyzer, MediaError, MediaInfo, MediaKind, MediaPreview, MediaProbe,
    ModelChoice, PlaybackEngine, PlaybackState, SettingsFacts, SoundMatcher, Thumbnail, TimeCode,
    TimeRange, Timeline, ToolCall, Transcript, TranscriptSegment, TranscriptWord, Usage,
    VideoExporter, WebError, WebItem, WebLibrary, WebPage, WebQuery,
};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::time::Duration;
use storage::{DataFolder, SqliteRepository};
use tempfile::TempDir;
use tokio::runtime::Runtime;

type Calls = Vec<(&'static str, Value)>;

const ABOUT_THE_AI: [&str; 6] = [
    "No has elegido una IA",
    "Antes de enviar",
    "La IA no",
    "Hace falta tu permiso",
    "Error interno",
    "No hay conexión",
];

#[derive(Default)]
struct Room {
    exported: Mutex<Vec<ExportRequest>>,
    playback: Mutex<PlaybackState>,
}

impl PlaybackEngine for Room {
    fn show(&self, _: Arc<Timeline>, _: HashMap<AssetId, Asset>, _: LightCopies) {}

    fn play(&self) {
        self.playback.lock().unwrap().playing = true;
    }

    fn pause(&self) {
        self.playback.lock().unwrap().playing = false;
    }

    fn seek(&self, to: TimeCode) {
        self.playback.lock().unwrap().position = to;
    }

    fn state(&self) -> PlaybackState {
        *self.playback.lock().unwrap()
    }

    fn compare(&self, _: Option<Comparison>) {}

    fn reveal(&self, _: Option<ColorStepId>) {}
}

impl MediaProbe for Room {
    fn probe(&self, path: &Path) -> std::result::Result<MediaInfo, MediaError> {
        let is_sound = path.extension().is_some_and(|extension| extension == "wav");
        let (kind, width, height) = if is_sound {
            (MediaKind::Audio, 0, 0)
        } else {
            (MediaKind::Video, 1080, 1920)
        };
        Ok(MediaInfo {
            kind,
            duration: Some(TimeCode::from_millis(40_000)),
            width,
            height,
            rotation_degrees: 0,
            frame_rate: None,
            has_audio: true,
            is_hdr: false,
        })
    }
}

impl MediaAnalyzer for Room {
    fn analyze(
        &self,
        _: &Asset,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> std::result::Result<Analysis, MediaError> {
        let range = TimeRange::new(TimeCode::ZERO, TimeCode::from_millis(4000)).unwrap();
        let word = TranscriptWord {
            text: "Hola".into(),
            range,
        };
        Ok(Analysis {
            transcript: Transcript {
                language: "es".into(),
                segments: vec![TranscriptSegment {
                    text: "Hola".into(),
                    range,
                    words: vec![word],
                }],
            },
            ..Analysis::default()
        })
    }

    fn beats(&self, _: &Asset, _: &CancelFlag) -> std::result::Result<Vec<TimeCode>, MediaError> {
        Ok(Vec::new())
    }
}

impl VideoExporter for Room {
    fn export(
        &self,
        request: &ExportRequest,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> std::result::Result<(), MediaError> {
        std::fs::write(&request.output, b"video").unwrap();
        self.exported.lock().unwrap().push(request.clone());
        Ok(())
    }
}

impl MediaPreview for Room {
    fn thumbnail(&self, _: &Asset, _: TimeCode) -> std::result::Result<Thumbnail, MediaError> {
        Err(MediaError::Cancelled)
    }

    fn waveform(&self, _: &Asset, _: &CancelFlag) -> std::result::Result<Vec<u8>, MediaError> {
        Ok(Vec::new())
    }

    fn frame(
        &self,
        _: &Timeline,
        _: &HashMap<AssetId, Asset>,
        _: TimeCode,
    ) -> std::result::Result<Thumbnail, MediaError> {
        Err(MediaError::Cancelled)
    }
}

impl FaceFinder for Room {
    fn faces(
        &self,
        _: &Asset,
        times: &[TimeCode],
        _: &CancelFlag,
    ) -> std::result::Result<Vec<Vec<Face>>, MediaError> {
        Ok(vec![Vec::new(); times.len()])
    }
}

impl SoundMatcher for Room {
    fn offsets(
        &self,
        _: &[Asset],
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> std::result::Result<Vec<TimeCode>, MediaError> {
        Err(MediaError::Cancelled)
    }
}

impl CameraMeter for Room {
    fn camera_path(
        &self,
        _: &Asset,
        _: TimeRange,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> std::result::Result<CameraPath, MediaError> {
        Err(MediaError::Cancelled)
    }
}

impl FontReader for Room {
    fn font_name(&self, _: &[u8]) -> Option<String> {
        None
    }
}

impl Dictation for Room {
    fn start(&self) -> std::result::Result<(), MediaError> {
        Err(MediaError::NoMicrophone)
    }

    fn finish(&self) -> std::result::Result<String, MediaError> {
        Err(MediaError::NoMicrophone)
    }

    fn cancel(&self) {}
}

impl Machine for Room {
    fn version(&self) -> String {
        String::new()
    }

    fn system(&self) -> String {
        String::new()
    }

    fn media_library(&self) -> String {
        String::new()
    }

    fn graphics(&self) -> Option<Graphics> {
        None
    }

    fn settings(&self) -> SettingsFacts {
        SettingsFacts::default()
    }

    fn recent_log(&self) -> Vec<LogLine> {
        Vec::new()
    }
}

#[async_trait]
impl WebLibrary for Room {
    async fn search(&self, _: &WebQuery) -> std::result::Result<WebPage, WebError> {
        Err(WebError::Offline)
    }

    async fn picture(&self, _: &str) -> std::result::Result<Vec<u8>, WebError> {
        Err(WebError::Offline)
    }

    async fn download(
        &self,
        _: &WebItem,
        _: &Path,
        _: &(dyn Fn(f32) + Send + Sync),
    ) -> std::result::Result<PathBuf, WebError> {
        Err(WebError::Offline)
    }
}

#[derive(Default)]
struct Cloud {
    turns: Mutex<VecDeque<Calls>>,
    sent: Mutex<Vec<String>>,
    connected: Mutex<usize>,
}

struct CloudModel(Arc<Cloud>);

#[async_trait]
impl AiProvider for CloudModel {
    fn model(&self) -> &'static str {
        "cloud"
    }

    fn is_remote(&self) -> bool {
        true
    }

    async fn converse(&self, request: &ChatRequest) -> std::result::Result<AssistantTurn, AiError> {
        if request
            .tools
            .iter()
            .any(|tool| tool.name == "choose_options")
        {
            return Err(AiError::Unavailable);
        }
        if let [ChatMessage::User(text)] = &request.messages[..] {
            self.0.sent.lock().unwrap().push(text.clone());
        }
        let turn = self.0.turns.lock().unwrap().pop_front();
        let calls = turn.ok_or(AiError::Unavailable)?.into_iter().zip(0..);
        Ok(AssistantTurn {
            calls: calls
                .map(|((name, input), index): (_, usize)| ToolCall {
                    id: index.to_string(),
                    name: name.into(),
                    input,
                })
                .collect(),
            native: Value::Null,
            usage: Usage::default(),
        })
    }
}

struct Clouds(Arc<Cloud>);

#[async_trait]
impl AiConnections for Clouds {
    fn connect(&self, _: &ModelChoice) -> std::result::Result<Arc<dyn AiProvider>, AiError> {
        *self.0.connected.lock().unwrap() += 1;
        Ok(Arc::new(CloudModel(Arc::clone(&self.0))))
    }

    async fn models(&self, _: Connection) -> std::result::Result<Vec<String>, AiError> {
        Ok(vec!["cloud".into()])
    }
}

struct Desk {
    person: Person,
    core: Arc<Core>,
    room: Arc<Room>,
    cloud: Arc<Cloud>,
    folder: TempDir,
}

fn real_core(folder: &TempDir, room: &Arc<Room>, cloud: &Arc<Cloud>) -> Core {
    let storage = SqliteRepository::open(&folder.path().join("db.sqlite")).unwrap();
    let storage = Arc::new(storage);
    Core::new(Ports {
        projects: storage.clone(),
        settings: storage.clone(),
        examples: storage.clone(),
        calls: storage,
        probe: room.clone(),
        analyzer: room.clone(),
        exporter: room.clone(),
        ai: Arc::new(Clouds(Arc::clone(cloud))),
        preview: room.clone(),
        faces: room.clone(),
        sounds: room.clone(),
        player: Some(room.clone()),
        dictation: room.clone(),
        light_copies: folder.path().join("light"),
        web: room.clone(),
        web_folder: folder.path().join("web"),
        files: Arc::new(DataFolder::open(folder.path())),
        light_copies_limit: 0,
        machine: room.clone(),
        fonts: room.clone(),
        brand_folder: folder.path().join("brand"),
        camera: room.clone(),
    })
}

impl Desk {
    fn new(has_ai: bool) -> Self {
        let folder = TempDir::new().unwrap();
        let (room, cloud) = (Arc::new(Room::default()), Arc::new(Cloud::default()));
        let core = Arc::new(real_core(&folder, &room, &cloud));
        if has_ai {
            let model = AiModelDto {
                connection: AiConnectionDto::ClaudeKey,
                model: "cloud".into(),
            };
            let chosen = AiSettingsDto {
                drafts: Some(model.clone()),
                changes: Some(model),
                posts: None,
            };
            block_on(core.save_ai_settings(chosen)).unwrap();
        }
        let shared = Arc::clone(&core) as SharedServices;
        Self {
            person: Person::using(shared, Arc::new(FakeServices::default())),
            core,
            room,
            cloud,
            folder,
        }
    }

    fn start_project(&mut self, files: &[&str]) {
        let person = &mut self.person;
        person.tab_until("the name", |seen| seen.in_field);
        person.write("mi viaje");
        person.tab_to("Crear");
        person.press(ENTER);
        person.tab_to("Importar");
        person.press(ENTER);
        assert!(std::mem::take(&mut person.asked_for_files));
        let paths = files.iter().map(|name| {
            let path = self.folder.path().join(name);
            std::fs::write(&path, name).unwrap();
            path
        });
        let paths = paths.collect();
        person.tell(Message::Editor(editor::Message::FilesChosen(paths)));
        let seen = person.look();
        for name in files {
            assert!(seen.shows(name), "{name} is not in the list");
        }
        assert_eq!(seen.times("Analizado"), files.len());
    }

    fn is_quiet(&mut self) {
        let seen = self.person.look();
        for text in ABOUT_THE_AI {
            assert!(!seen.shows(text), "{text} is in the way");
        }
        assert!(!self.person.app.choosing_ai);
    }

    fn write_in_field(&mut self, number: usize, words: &str) {
        let person = &mut self.person;
        for _ in 0..number {
            person.tab_until("a field", |seen| seen.in_field);
        }
        person.write(words);
        person.press(ENTER);
    }

    fn put_music_under_the_video(&mut self) -> Uuid {
        self.person.tab_to("Más opciones…");
        self.person.press(ENTER);
        self.person.tab_to("Todo");
        self.person.press(ENTER);
        self.person.press(ESCAPE);
        self.person.tab_to("+ Pista audio");
        self.person.press(ENTER);
        self.person.press(Key::Named(Named::End));
        let project = self.person.editor().project_id();
        let assets = block_on(self.core.assets(project)).unwrap();
        let song = assets.iter().find(|asset| asset.path.ends_with("wav"));
        let song = song.unwrap().id;
        let place = editor::Message::Place(song, PlaceMode::Insert);
        self.person.tell(Message::Editor(place));

        let timeline = self.timeline();
        let sounds = timeline.tracks.iter();
        let sounds: Vec<_> = sounds
            .filter(|track| track.kind == TrackType::Audio)
            .collect();
        let clip = sounds[0].clips.last().unwrap();
        let drag = crate::timeline::Gesture::Move {
            clips: vec![clip.id],
            delta: -clip.start_ticks,
            track: Some(sounds[1].id),
            insert: false,
        };
        self.person
            .tell(Message::Editor(editor::Message::Gesture(drag)));
        let timeline = self.timeline();
        assert_eq!(timeline.duration_ticks, 40 * contracts::TICKS_PER_SECOND);
        let used = timeline.tracks.iter().filter(|track| {
            let is_full = track.clips.len() == 1;
            track.kind == TrackType::Audio && is_full
        });
        assert_eq!(used.count(), 2, "the voice stays above the music");
        song
    }

    fn timeline(&self) -> Arc<contracts::TimelineDto> {
        let project = self.person.editor().project_id();
        block_on(self.core.snapshot(project)).unwrap()
    }
}

fn within_two_minutes(work: fn()) {
    let (ended, news) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = Runtime::new().unwrap();
        let inside = runtime.enter();
        work();
        drop(inside);
        ended.send(()).unwrap();
    });
    let result = news.recv_timeout(Duration::from_secs(120));
    result.expect("the steps fail or never end");
}

fn shows_content(timeline: &Timeline, is_wanted: impl Fn(&Content) -> bool) -> bool {
    timeline.clips().any(|(_, clip)| is_wanted(&clip.content))
}

#[test]
fn a_video_is_made_from_start_to_end_without_any_ai_and_nobody_asks_for_one() {
    within_two_minutes(make_a_video_without_ai);
}

fn make_a_video_without_ai() {
    let mut desk = Desk::new(false);
    desk.is_quiet();
    desk.start_project(&["playa.mp4", "cancion.wav"]);
    desk.is_quiet();

    desk.person.tab_to("Insertar");
    desk.person.press(ENTER);
    assert_eq!(
        desk.timeline().duration_ticks,
        40 * contracts::TICKS_PER_SECOND
    );
    desk.person.tab_to("Crear subtítulos");
    desk.person.press(ENTER);
    desk.person.press(Key::Named(Named::Home));
    desk.person.tab_to("Título");
    desk.person.press(ENTER);
    desk.is_quiet();

    let song = desk.put_music_under_the_video();
    let area = desk.person.timeline_area();
    let on_lanes = |seen: &Seen| seen.focused() == Some(area);
    desk.person.tab_until("the timeline", on_lanes);
    let before = desk.person.clips();
    desk.person.press(Key::Named(Named::Home));
    for _ in 0..10 {
        desk.person.press(Key::Named(Named::ArrowRight));
    }
    desk.person
        .hold(Key::Character("k".into()), Modifiers::COMMAND);
    assert!(desk.person.clips() > before, "nothing was divided");
    desk.person
        .hold(Key::Character("z".into()), Modifiers::COMMAND);
    assert_eq!(desk.person.clips(), before);
    desk.is_quiet();

    desk.person.tab_to("Exportar");
    desk.person.press(ENTER);
    desk.person.tab_to("Guardar como…");
    desk.person.press(ENTER);
    assert!(desk.person.asked_where);
    let output = desk.folder.path().join("viaje.mp4");
    let chosen = editor::Message::ExportChosen(Some(output.clone()));
    desk.person.tell(Message::Editor(chosen));
    assert!(desk.person.look().shows("Exportado en"));
    desk.is_quiet();
    let made = desk.room.exported.lock().unwrap()[0].clone();
    assert!(made.output.starts_with(desk.folder.path()));
    let song = AssetId::from_uuid(song);
    let has = |is_wanted: fn(&Content) -> bool| shows_content(&made.timeline, is_wanted);
    assert!(has(|content| matches!(content, Content::Title { .. })));
    assert!(has(|content| matches!(content, Content::Caption { .. })));
    let is_song =
        |content: &Content| matches!(content, Content::Asset { asset_id, .. } if *asset_id == song);
    assert!(shows_content(&made.timeline, is_song));
    assert_eq!(*desk.cloud.connected.lock().unwrap(), 0);
}

#[test]
fn the_notice_shows_what_leaves_and_nothing_leaves_before_it_is_accepted() {
    within_two_minutes(answer_the_notice);
}

fn answer_the_notice() {
    let mut desk = Desk::new(true);
    desk.start_project(&["playa.mp4"]);
    let clip = json!({"ref": "c1", "asset_ref": "a1", "source_in_ms": 0, "source_out_ms": 30_000});
    let close = || vec![("finish_draft", json!({"summary": "Hecho"}))];
    let turns = [vec![("add_clip", clip)], close(), close()];
    desk.cloud.turns.lock().unwrap().extend(turns);
    desk.write_in_field(1, "un resumen");
    let seen = desk.person.look();
    for text in [
        "Antes de enviar",
        "Este texto saldrá de tu equipo",
        "el resultado de sus cambios",
        "un resumen",
    ] {
        assert!(seen.shows(text), "{text}");
    }
    assert!(desk.cloud.sent.lock().unwrap().is_empty());
    desk.person.tab_to("Cancelar");
    desk.person.press(ENTER);
    assert!(desk.cloud.sent.lock().unwrap().is_empty());
    assert_eq!(desk.person.clips(), 0);

    desk.person.tab_to("Generar borrador");
    desk.person.press(ENTER);
    let seen = desk.person.look();
    desk.person.tab_to("Permitir y continuar");
    desk.person.press(ENTER);
    let sent = desk.cloud.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(seen.shows(&sent[0]), "the notice is not the message");
    assert!(desk.person.look().shows("Hecho"));
    assert!(desk.person.clips() > 1);

    let count = desk.person.clips();
    let area = desk.person.timeline_area();
    let on_lanes = |seen: &Seen| seen.focused() == Some(area);
    desk.person.tab_until("the timeline", on_lanes);
    desk.person
        .hold(Key::Character("a".into()), Modifiers::COMMAND);
    desk.person.press(Key::Named(Named::Delete));
    assert_eq!(desk.person.clips(), 0, "a piece of the draft stays");
    desk.person
        .hold(Key::Character("z".into()), Modifiers::COMMAND);
    assert_eq!(desk.person.clips(), count);
}

#[test]
fn without_connection_the_ai_says_so_and_the_request_and_the_edit_stay() {
    within_two_minutes(ask_without_connection);
}

fn ask_without_connection() {
    let mut desk = Desk::new(true);
    block_on(desk.core.set_cloud_consent(true)).unwrap();
    desk.start_project(&["playa.mp4"]);
    desk.person.tab_to("Insertar");
    desk.person.press(ENTER);
    let before = desk.timeline();
    desk.write_in_field(2, "mas corto");
    let seen = desk.person.look();
    assert!(seen.shows("comprueba tu conexión a internet"));
    assert_eq!(desk.person.editor().typed_request(), "mas corto");
    assert_eq!(desk.timeline(), before);
    let english = Language::English.error(&contracts::ServiceError::Unavailable {
        service: "assistant".into(),
        retry_after_ms: None,
    });
    assert!(english.contains("check your internet connection"));

    desk.person.tab_to("Crear subtítulos");
    desk.person.press(ENTER);
    let captioned = desk.timeline();
    let track = captioned.tracks.iter();
    let mut captions = track.filter(|track| track.kind == TrackType::Caption);
    let clip = &captions.next().unwrap().clips[0];
    assert!(matches!(clip.kind, ClipKind::Caption { .. }));
}
