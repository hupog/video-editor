#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

#[path = "workflow/brand.rs"]
mod brand;
#[path = "workflow/colors.rs"]
mod colors;
#[path = "workflow/effects.rs"]
mod effects;
#[path = "workflow/examples.rs"]
mod examples;
#[path = "workflow/formats.rs"]
mod formats;
#[path = "workflow/joined.rs"]
mod joined;
#[path = "workflow/missing.rs"]
mod missing;
#[path = "workflow/montage.rs"]
mod montage;
#[path = "workflow/nesting.rs"]
mod nesting;
#[cfg(unix)]
#[path = "workflow/outbound.rs"]
mod outbound;
#[path = "workflow/publishing.rs"]
mod publishing;
#[path = "workflow/refining.rs"]
mod refining;
#[path = "workflow/remade.rs"]
mod remade;
#[path = "workflow/rhythm.rs"]
mod rhythm;
#[path = "workflow/sound.rs"]
mod sound;
#[path = "workflow/steady.rs"]
mod steady;
#[path = "workflow/support.rs"]
mod support;
#[path = "workflow/titles.rs"]
mod titles;
#[path = "workflow/toolbox.rs"]
mod toolbox;
#[path = "workflow/voice.rs"]
mod voice;
#[path = "workflow/web.rs"]
mod web;

use application::{Core, Ports};
use async_trait::async_trait;
use contracts::{
    AiConnectionDto, AiEditService, AiModelDto, AiRequestDto, AiSettingsDto, AnalysisService,
    BriefDto, CaptionLook, ClipDto, ClipEdge, ClipKind, Curve, DictationService, EventStream,
    ExampleChoiceDto, ExportDto, ExportService, ExportSettingsDto, FormatDto, IntegrationEvent,
    JobId, JobOutcome, JobService, JobState, KeyframeDto, LookDto, LookProperty, LutDto, MaskDto,
    MaskShapeDto, MediaLibraryService, PlaceMode, PlaybackService, ProjectService, ServiceError,
    SettingsService, TextStyleDto, TimelineCommandDto, TimelineDto, TimelineService, TrackType,
    TrimStyle, VolumeDto,
};
use domain::{
    AiConnections, AiError, AiProvider, Analysis, Asset, AssetId, AssistantTurn, CancelFlag,
    ChatMessage, ChatRequest, Connection, Dictation, ExportRequest, Face, FaceFinder, FontReader,
    LightCopies, MediaAnalyzer, MediaError, MediaInfo, MediaKind, MediaPreview, MediaProbe,
    ModelChoice, PlaybackEngine, PlaybackState, SoundMatcher, Thumbnail, TimeCode, TimeRange,
    Timeline, ToolCall, Transcript, TranscriptSegment, TranscriptWord, Usage, VideoExporter,
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use storage::{DataFolder, SqliteRepository};
use tempfile::TempDir;
use tokio::sync::Notify;
use uuid::Uuid;

struct FakeMedia;

impl MediaProbe for FakeMedia {
    fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        if path.to_string_lossy().ends_with("broken.webm") {
            return Err(MediaError::Unsupported("broken".into()));
        }
        if path.extension().is_some_and(|extension| extension == "wav") {
            return Ok(MediaInfo {
                kind: MediaKind::Audio,
                duration: Some(TimeCode::from_millis(3000)),
                width: 0,
                height: 0,
                rotation_degrees: 0,
                frame_rate: None,
                has_audio: true,
                is_hdr: false,
            });
        }
        if path.extension().is_some_and(|extension| extension == "png") {
            return Ok(brand::LOGO);
        }
        let is_large = path.ends_with("large.mp4");
        let (width, height) = if is_large { (3840, 2160) } else { (1920, 1080) };
        let is_sound = path.extension().is_some_and(|extension| extension == "wav");
        Ok(MediaInfo {
            kind: if is_sound {
                MediaKind::Audio
            } else {
                MediaKind::Video
            },
            duration: Some(TimeCode::from_millis(60_000)),
            width,
            height,
            rotation_degrees: 0,
            frame_rate: None,
            has_audio: true,
            is_hdr: false,
        })
    }
}

impl FontReader for FakeMedia {
    fn font_name(&self, data: &[u8]) -> Option<String> {
        data.ends_with(b"good").then(|| "Prueba Bold".into())
    }
}

impl MediaAnalyzer for FakeMedia {
    fn analyze(
        &self,
        asset: &Asset,
        _: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<Analysis, MediaError> {
        progress(0.5);
        let is_mute = asset.path.ends_with("unheard.mp4") && asset.info.has_audio;
        if is_mute || asset.path.ends_with("unheard.wav") {
            return Err(MediaError::NoSpeechModel);
        }
        let range = TimeRange::new(TimeCode::ZERO, TimeCode::from_millis(5000)).unwrap();
        let word = if asset.path.ends_with("hum.wav") {
            "."
        } else {
            "Hola"
        };
        let finished = ["finished.mp4", "unheard.mp4"];
        let scene_cuts = if finished.iter().any(|name| asset.path.ends_with(name)) {
            vec![TimeCode::from_millis(20_000), TimeCode::from_millis(40_000)]
        } else {
            Vec::new()
        };
        Ok(Analysis {
            scene_cuts,
            transcript: Transcript {
                language: "es".into(),
                segments: vec![TranscriptSegment {
                    text: "Hola a todos".into(),
                    range,
                    words: vec![TranscriptWord {
                        text: word.into(),
                        range,
                    }],
                }],
            },
            ..Analysis::default()
        })
    }

    fn beats(&self, asset: &Asset, _: &CancelFlag) -> Result<Vec<TimeCode>, MediaError> {
        let is_song = asset.path.ends_with("song.wav");
        let beats = (0..120).map(|beat| TimeCode::from_millis(beat * 500));
        Ok(beats.filter(|_| is_song).collect())
    }
}

impl VideoExporter for FakeMedia {
    fn export(
        &self,
        _: &ExportRequest,
        cancel: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(MediaError::Cancelled)
    }
}

impl Dictation for FakeMedia {
    fn start(&self) -> Result<(), MediaError> {
        Err(MediaError::NoMicrophone)
    }

    fn finish(&self) -> Result<String, MediaError> {
        Ok("un reel de Laura".into())
    }

    fn cancel(&self) {}
}

impl FaceFinder for FakeMedia {
    fn faces(
        &self,
        _: &Asset,
        times: &[TimeCode],
        _: &CancelFlag,
    ) -> Result<Vec<Vec<Face>>, MediaError> {
        let face = Face {
            x: 0.3,
            y: 0.4,
            width: 0.1,
        };
        Ok(vec![vec![face]; times.len()])
    }
}

impl SoundMatcher for FakeMedia {
    fn offsets(
        &self,
        recordings: &[Asset],
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> Result<Vec<TimeCode>, MediaError> {
        recordings
            .iter()
            .map(|asset| {
                let name = asset.path.file_stem().unwrap().to_string_lossy();
                let started = name.rsplit('-').next().unwrap().parse();
                started
                    .map(TimeCode::from_millis)
                    .map_err(|_| MediaError::NoSharedSound(name.into_owned()))
            })
            .collect()
    }
}

impl MediaPreview for FakeMedia {
    fn thumbnail(&self, _: &Asset, _: TimeCode) -> Result<Thumbnail, MediaError> {
        Err(MediaError::Cancelled)
    }

    fn waveform(&self, _: &Asset, _: &CancelFlag) -> Result<Vec<u8>, MediaError> {
        Ok(Vec::new())
    }

    fn frame(
        &self,
        timeline: &Timeline,
        _: &HashMap<AssetId, Asset>,
        at: TimeCode,
    ) -> Result<Thumbnail, MediaError> {
        Ok(colors::painted(timeline, at))
    }
}

struct Script {
    remote: bool,
    turns: Mutex<Vec<Vec<(&'static str, Value)>>>,
    seen: Mutex<Vec<ChatRequest>>,
    options: Mutex<Option<Value>>,
    wake: Notify,
}

impl Script {
    fn new(remote: bool, mut turns: Vec<Vec<(&'static str, Value)>>) -> Arc<Self> {
        turns.reverse();
        Arc::new(Self {
            remote,
            turns: Mutex::new(turns),
            seen: Mutex::default(),
            options: Mutex::default(),
            wake: Notify::new(),
        })
    }
}

#[async_trait]
impl AiProvider for Script {
    fn model(&self) -> &'static str {
        "script"
    }

    fn is_remote(&self) -> bool {
        self.remote
    }

    async fn converse(&self, request: &ChatRequest) -> Result<AssistantTurn, AiError> {
        if request.tools.iter().any(|tool| tool.name == toolbox::TOOL) {
            return self.choice_of_options().await;
        }
        self.seen.lock().unwrap().push(request.clone());
        let read_back = matches!(
            request.messages.last(),
            Some(ChatMessage::ToolResults(results))
                if results.iter().any(|result| result.content.starts_with("Not closed yet"))
        );
        let next = if read_back {
            Some(vec![done()])
        } else {
            self.turns.lock().unwrap().pop()
        };
        let turn = if let Some(turn) = next {
            turn
        } else {
            self.wake.notified().await;
            self.turns.lock().unwrap().pop().unwrap()
        };
        Ok(AssistantTurn {
            calls: turn
                .into_iter()
                .enumerate()
                .map(|(index, (name, input))| ToolCall {
                    id: index.to_string(),
                    name: name.into(),
                    input,
                })
                .collect(),
            native: Value::Null,
            usage: Usage {
                input_tokens: 10,
                output_tokens: 5,
            },
        })
    }
}

struct Scripted(Arc<Script>);

#[async_trait]
impl AiConnections for Scripted {
    fn connect(&self, _: &ModelChoice) -> Result<Arc<dyn AiProvider>, AiError> {
        Ok(self.0.clone())
    }

    async fn models(&self, _: Connection) -> Result<Vec<String>, AiError> {
        Ok(vec!["script".into()])
    }
}

struct Setup {
    core: Core,
    project: Uuid,
    folder: TempDir,
}

#[derive(Default)]
struct FakePlayer(
    Mutex<Vec<(u32, u32, usize)>>,
    AtomicUsize,
    Mutex<Option<domain::Comparison>>,
);

impl PlaybackEngine for FakePlayer {
    fn show(&self, timeline: Arc<Timeline>, _: HashMap<AssetId, Asset>, light: LightCopies) {
        self.1.fetch_add(light.len(), Ordering::Relaxed);
        let canvas = timeline.canvas();
        let shown = (canvas.width, canvas.height, timeline.clips().count());
        self.0.lock().unwrap().push(shown);
    }

    fn play(&self) {}

    fn pause(&self) {}

    fn seek(&self, _: TimeCode) {}

    fn compare(&self, comparison: Option<domain::Comparison>) {
        *self.2.lock().unwrap() = comparison;
    }

    fn reveal(&self, _: Option<domain::ColorStepId>) {}

    fn state(&self) -> PlaybackState {
        PlaybackState::default()
    }
}

fn core_at(folder: &TempDir, assistant: Arc<Script>) -> Core {
    core_with(folder, assistant, None, Arc::new(FakeMedia))
}

fn core_with(
    folder: &TempDir,
    assistant: Arc<Script>,
    player: Option<Arc<dyn PlaybackEngine>>,
    exporter: Arc<dyn VideoExporter>,
) -> Core {
    core_seeing(folder, assistant, player, exporter, Arc::new(FakeMedia))
}

fn core_seeing(
    folder: &TempDir,
    assistant: Arc<Script>,
    player: Option<Arc<dyn PlaybackEngine>>,
    exporter: Arc<dyn VideoExporter>,
    faces: Arc<dyn FaceFinder>,
) -> Core {
    Core::new(ports(folder, assistant, player, exporter, faces))
}

fn ports(
    folder: &TempDir,
    assistant: Arc<Script>,
    player: Option<Arc<dyn PlaybackEngine>>,
    exporter: Arc<dyn VideoExporter>,
    faces: Arc<dyn FaceFinder>,
) -> Ports {
    let storage = Arc::new(SqliteRepository::open(&folder.path().join("db.sqlite")).unwrap());
    Ports {
        projects: storage.clone(),
        settings: storage.clone(),
        examples: storage.clone(),
        calls: storage,
        probe: Arc::new(FakeMedia),
        analyzer: Arc::new(FakeMedia),
        exporter,
        ai: Arc::new(Scripted(assistant)),
        preview: Arc::new(FakeMedia),
        faces,
        sounds: Arc::new(FakeMedia),
        player,
        dictation: Arc::new(FakeMedia),
        light_copies: folder.path().join("light-copies"),
        web: Arc::new(web::FakeLibrary),
        web_folder: folder.path().join("web-media"),
        files: Arc::new(DataFolder::open(folder.path())),
        light_copies_limit: 100,
        machine: Arc::new(support::FakeMachine),
        fonts: Arc::new(FakeMedia),
        brand_folder: folder.path().join("brand"),
        camera: Arc::new(steady::ShakyCamera::default()),
    }
}

fn options(output: String) -> ExportDto {
    ExportDto {
        output,
        formats: Vec::new(),
        social_loudness: true,
        platform: None,
        settings: ExportSettingsDto::default(),
        subtitles: contracts::SubtitleOutputDto::InVideo,
    }
}

async fn setup(assistant: Arc<Script>) -> Setup {
    let folder = TempDir::new().unwrap();
    let source = folder.path().join("talk.mp4");
    std::fs::write(&source, b"media").unwrap();
    let core = core_at(&folder, assistant);
    let model = AiModelDto {
        connection: AiConnectionDto::Local,
        model: "script".into(),
    };
    let chosen = AiSettingsDto {
        drafts: Some(model.clone()),
        changes: Some(model),
        posts: None,
    };
    core.save_ai_settings(chosen).await.unwrap();
    let project = core.create("Demo".into()).await.unwrap().id;
    let path = source.to_string_lossy().into_owned();
    let job = core.import(project, vec![path]).await.unwrap();
    let JobState::Succeeded {
        outcome: JobOutcome::AssetsImported { assets },
    } = finish(&core, job).await
    else {
        panic!("the import must succeed");
    };
    let job = core.analyze(project, assets[0]).await.unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Succeeded { .. }
    ));
    Setup {
        core,
        project,
        folder,
    }
}

async fn finish(core: &Core, job: JobId) -> JobState {
    let mut updates = core.watch(job).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(status) = updates.next().await {
            if status.state.is_final() {
                return status.state;
            }
        }
        panic!("the job ended without a final state")
    })
    .await
    .unwrap()
}

fn brief() -> BriefDto {
    BriefDto {
        text: "Un vídeo de prueba".into(),
        min_seconds: 3,
        max_seconds: 6,
        example: ExampleChoiceDto::Similar,
    }
}

fn clip(name: &str, from: i64, to: i64) -> (&'static str, Value) {
    (
        "add_clip",
        json!({"ref": name, "asset_ref": "a1", "source_in_ms": from, "source_out_ms": to}),
    )
}

fn done() -> (&'static str, Value) {
    ("finish_draft", json!({"summary": "Listo"}))
}

#[tokio::test]
async fn a_draft_is_one_undoable_step_that_survives_a_restart() {
    let script = Script::new(
        false,
        vec![
            vec![clip("c1", 0, 2000)],
            vec![done()],
            vec![clip("c2", 3000, 5000), done()],
        ],
    );
    let Setup {
        core,
        project,
        folder,
    } = setup(script.clone()).await;
    let mut events = core.subscribe();
    let job = core.generate_draft(project, brief()).await.unwrap();
    let state = finish(&core, job).await;
    assert_eq!(
        state,
        JobState::Succeeded {
            outcome: JobOutcome::TimelineEdited {
                revision: 1,
                summary: "Listo".into()
            }
        }
    );
    assert_eq!(
        events.next().await.unwrap().event,
        IntegrationEvent::TimelineChanged {
            project_id: project,
            revision: 1
        }
    );
    let seen = script.seen.lock().unwrap().clone();
    assert!(seen.iter().any(|request| matches!(
        request.messages.last(),
        Some(ChatMessage::ToolResults(results)) if results[0].is_error
    )));

    let edited = core.snapshot(project).await.unwrap();
    drop(core);
    let core = core_at(&folder, script);
    assert_eq!(core.snapshot(project).await.unwrap(), edited);
    let empty = core.undo(project).await.unwrap();
    assert_eq!((empty.tracks.len(), empty.can_undo), (0, false));
    assert_eq!(core.redo(project).await.unwrap().tracks, edited.tracks);
}

#[tokio::test]
async fn an_edit_on_an_old_revision_is_a_conflict() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup { core, project, .. } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let timeline = core.snapshot(project).await.unwrap();
    let command = TimelineCommandDto::Split {
        clip: timeline.tracks[0].clips[0].id,
        at_ticks: contracts::TICKS_PER_SECOND,
    };
    let split = core.apply(project, 1, vec![command.clone()]).await.unwrap();
    assert_eq!(split.tracks[0].clips.len(), 2);
    assert_eq!(
        core.apply(project, 1, vec![command]).await,
        Err(ServiceError::Conflict {
            current_revision: 2
        })
    );
}

#[tokio::test]
async fn the_assistant_gets_two_corrections_and_the_timeline_stays_untouched() {
    let script = Script::new(false, vec![vec![done()], vec![done()], vec![done()]]);
    let Setup { core, project, .. } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Failed {
            error: ServiceError::AssistantFailed { .. }
        }
    ));
    assert_eq!(core.snapshot(project).await.unwrap().revision, 0);
}

#[tokio::test]
async fn a_remote_assistant_needs_consent_and_the_preview_is_what_is_sent() {
    let script = Script::new(true, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup { core, project, .. } = setup(script.clone()).await;
    assert_eq!(
        core.generate_draft(project, brief()).await,
        Err(ServiceError::ConsentRequired)
    );
    assert!(script.seen.lock().unwrap().is_empty());
    let preview = core
        .preview_outbound(project, AiRequestDto::Draft { brief: brief() })
        .await
        .unwrap();
    core.set_cloud_consent(true).await.unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let sent = script.seen.lock().unwrap()[0].messages.clone();
    assert_eq!(sent, [ChatMessage::User(preview)]);
}

#[tokio::test]
async fn cancelling_stops_a_draft_and_an_export_within_a_second() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup {
        core,
        project,
        folder,
    } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let draft = core.generate_draft(project, brief()).await.unwrap();
    let output = folder.path().join("out.mp4").to_string_lossy().into_owned();
    let export = core.export(project, options(output)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    for job in [draft, export] {
        core.cancel(job).await.unwrap();
        let state = tokio::time::timeout(Duration::from_secs(1), finish(&core, job)).await;
        assert_eq!(state.unwrap(), JobState::Cancelled);
    }
}

#[tokio::test]
async fn an_export_never_replaces_a_source_file() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup {
        core,
        project,
        folder,
    } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let source = folder.path().join("talk.mp4");
    let result = core
        .export(project, options(source.to_string_lossy().into_owned()))
        .await;
    assert!(matches!(result, Err(ServiceError::Invalid { .. })));
}

#[tokio::test]
async fn the_core_follows_the_shared_contract() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup {
        core,
        project,
        folder: _folder,
    } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    contract_tests::check(&core, project, job).await;
}

fn clips(timeline: &TimelineDto, kind: TrackType) -> Vec<&ClipDto> {
    timeline
        .tracks
        .iter()
        .filter(|track| track.kind == kind)
        .flat_map(|track| &track.clips)
        .collect()
}

#[tokio::test]
async fn a_video_can_be_edited_from_start_to_end_without_the_assistant() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = |from: i64, at: i64| TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: from * second,
        duration_ticks: 4 * second,
        track: None,
        at_ticks: at * second,
        mode: PlaceMode::Insert,
    };
    let title = |at: i64| TimelineCommandDto::PlaceTitle {
        text: "Hola".into(),
        at_ticks: at * second,
        duration_ticks: 2 * second,
    };
    let first = core
        .apply(
            project,
            0,
            vec![place(0, 0), place(10, 2), title(1), title(2)],
        )
        .await
        .unwrap();
    let media: Vec<_> = clips(&first, TrackType::Video)
        .into_iter()
        .filter(|clip| matches!(clip.kind, ClipKind::Asset { .. }))
        .map(|clip| clip.start_ticks / second)
        .collect();
    assert_eq!(media, [0, 2, 6]);
    assert_eq!(clips(&first, TrackType::Audio).len(), 3);
    assert_eq!(first.tracks.len(), 4, "overlapping titles need two tracks");

    let chosen = clips(&first, TrackType::Video)[0].id;
    let words = clips(&first, TrackType::Video)
        .into_iter()
        .find(|clip| matches!(clip.kind, ClipKind::Title { .. }))
        .unwrap()
        .id;
    let look = LookDto {
        scale: 1.5,
        opacity: 0.5,
        ..LookDto::default()
    };
    let content = core.copy(project, vec![chosen]).await.unwrap();
    let second_edit = core
        .apply(
            project,
            1,
            vec![
                TimelineCommandDto::SetLook { clip: chosen, look },
                TimelineCommandDto::SetSpeed {
                    clip: chosen,
                    percent: 200.0,
                },
                TimelineCommandDto::SetText {
                    clip: words,
                    text: "Adiós".into(),
                },
                TimelineCommandDto::PasteClips {
                    content,
                    at_ticks: 20 * second,
                    mode: PlaceMode::Overwrite,
                },
            ],
        )
        .await
        .unwrap();
    let edited = clips(&second_edit, TrackType::Video);
    assert_eq!(edited[0].look, look);
    assert_eq!(edited[0].duration_ticks, second);
    let copy = edited
        .iter()
        .find(|clip| clip.start_ticks == 20 * second)
        .unwrap();
    assert!((copy.speed_percent - 100.0).abs() < 0.01 && copy.id != chosen);
    let sound = clips(&second_edit, TrackType::Audio);
    let sound = sound
        .iter()
        .find(|clip| clip.start_ticks == 20 * second)
        .unwrap();
    assert!(sound.link_id.is_some() && sound.link_id == copy.link_id);
    assert!(
        edited
            .iter()
            .any(|clip| { matches!(&clip.kind, ClipKind::Title { text } if text == "Adiós") })
    );
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, first.tracks);
}

#[tokio::test]
async fn trimming_an_edge_shortens_picture_and_sound() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 5 * second,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = core.apply(project, 0, vec![place]).await.unwrap();
    let trim = TimelineCommandDto::Trim {
        clip: clips(&placed, TrackType::Video)[0].id,
        edge: ClipEdge::End,
        delta_ticks: -second,
        style: TrimStyle::Normal,
    };
    let trimmed = core.apply(project, 1, vec![trim]).await.unwrap();
    for kind in [TrackType::Video, TrackType::Audio] {
        assert_eq!(clips(&trimmed, kind)[0].duration_ticks, 4 * second);
    }
}

#[tokio::test]
async fn a_copied_clip_can_be_pasted_after_deleting_it() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let place = TimelineCommandDto::PlaceAsset {
        asset: core.assets(project).await.unwrap()[0].id,
        source_start_ticks: 0,
        duration_ticks: 5 * second,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = core.apply(project, 0, vec![place]).await.unwrap();
    let chosen = clips(&placed, TrackType::Video)[0].id;
    let content = core.copy(project, vec![chosen]).await.unwrap();
    let commands = vec![
        TimelineCommandDto::RemoveClips {
            clips: vec![chosen],
            ripple: false,
        },
        TimelineCommandDto::PasteClips {
            content,
            at_ticks: second,
            mode: PlaceMode::Overwrite,
        },
    ];
    let pasted = core.apply(project, 1, commands).await.unwrap();
    for kind in [TrackType::Video, TrackType::Audio] {
        let starts: Vec<_> = clips(&pasted, kind)
            .iter()
            .map(|clip| clip.start_ticks)
            .collect();
        assert_eq!(starts, [second]);
    }
}

#[tokio::test]
async fn an_edit_made_while_the_assistant_works_does_not_lose_the_draft() {
    let script = Script::new(false, vec![]);
    let Setup { core, project, .. } = setup(script.clone()).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    let marker = TimelineCommandDto::AddMarker {
        at_ticks: 0,
        label: "Idea".into(),
    };
    core.apply(project, 0, vec![marker]).await.unwrap();
    script
        .turns
        .lock()
        .unwrap()
        .push(vec![clip("c1", 0, 4000), done()]);
    script.wake.notify_one();
    let state = finish(&core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let edited = core.snapshot(project).await.unwrap();
    assert_eq!(edited.markers.len(), 1);
    assert_eq!(clips(&edited, TrackType::Video).len(), 1);
}

#[tokio::test]
async fn the_news_of_a_job_end_with_it() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup { core, project, .. } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let updates = core.watch(job).await.unwrap();
    let all = tokio::time::timeout(Duration::from_secs(1), updates.collect::<Vec<_>>());
    assert_eq!(all.await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_job_waiting_in_the_queue_can_be_cancelled() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup {
        core,
        project,
        folder,
    } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let output = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
    let running = core
        .export(project, options(output("a.mp4")))
        .await
        .unwrap();
    let queued = core
        .export(project, options(output("b.mp4")))
        .await
        .unwrap();
    core.cancel(queued).await.unwrap();
    assert_eq!(finish(&core, queued).await, JobState::Cancelled);
    assert!(!core.status(running).await.unwrap().state.is_final());
    core.cancel(running).await.unwrap();
    assert_eq!(finish(&core, running).await, JobState::Cancelled);
}

#[tokio::test]
async fn a_reply_with_a_failed_call_does_not_close_the_change() {
    let trim = |from: i64, to: i64| {
        (
            "trim_clip",
            json!({"ref": "c1", "source_in_ms": from, "source_out_ms": to}),
        )
    };
    let script = Script::new(
        false,
        vec![
            vec![clip("c1", 0, 4000), done()],
            vec![trim(4000, 0), done()],
            vec![trim(0, 3000), done()],
        ],
    );
    let Setup { core, project, .. } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let job = core.refine(project, "Más corto".into()).await.unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Succeeded { .. }
    ));
    let edited = core.snapshot(project).await.unwrap();
    assert_eq!(edited.duration_ticks, 3 * contracts::TICKS_PER_SECOND);
}

#[tokio::test]
async fn each_task_uses_the_assistant_chosen_for_it() {
    let script = Script::new(false, vec![vec![("ready", json!({}))]]);
    let setup = setup(script).await;
    let mut settings = setup.core.ai_settings().await.unwrap();
    assert_eq!(settings.drafts, settings.changes);
    let model = settings.drafts.take().unwrap();
    setup.core.save_ai_settings(settings).await.unwrap();
    let brief = BriefDto {
        text: "Demo".into(),
        min_seconds: 1,
        max_seconds: 5,
        example: ExampleChoiceDto::None,
    };
    assert_eq!(
        setup.core.generate_draft(setup.project, brief).await,
        Err(ServiceError::AssistantOff)
    );
    assert!(setup.core.test_ai(model.clone()).await.is_ok());
    let unsafe_model = AiModelDto {
        model: "--resume".into(),
        ..model
    };
    assert!(matches!(
        setup.core.test_ai(unsafe_model).await,
        Err(ServiceError::Invalid { .. })
    ));
}

#[tokio::test]
async fn watching_a_source_is_not_interrupted_by_edits() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let player = Arc::new(FakePlayer::default());
    let script = Script::new(false, Vec::new());
    let core = core_with(
        &setup.folder,
        script,
        Some(player.clone()),
        Arc::new(FakeMedia),
    );
    let asset = core.assets(setup.project).await.unwrap()[0].id;
    core.open(setup.project).unwrap();
    core.open_source(setup.project, asset).unwrap();
    let revision = core.snapshot(setup.project).await.unwrap().revision;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: contracts::TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    core.apply(setup.project, revision, vec![place])
        .await
        .unwrap();
    core.open(setup.project).unwrap();
    assert_eq!(
        *player.0.lock().unwrap(),
        [(1080, 1920, 0), (1920, 1080, 2), (1080, 1920, 2)]
    );
}

fn captions(timeline: &TimelineDto) -> Vec<(i64, String)> {
    let track = timeline
        .tracks
        .iter()
        .find(|track| track.kind == TrackType::Caption);
    track.map_or_else(Vec::new, |track| {
        track
            .clips
            .iter()
            .map(|clip| match &clip.kind {
                ClipKind::Caption { text, .. } => (clip.start_ticks, text.clone()),
                other => panic!("not a caption: {other:?}"),
            })
            .collect()
    })
}

#[tokio::test]
async fn captions_are_created_by_hand_and_follow_what_is_placed() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let asset = setup.core.assets(setup.project).await.unwrap()[0].id;
    let second = contracts::TICKS_PER_SECOND;
    let place = |from: i64, at: i64| TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: from * second,
        duration_ticks: 5 * second,
        track: None,
        at_ticks: at * second,
        mode: PlaceMode::Overwrite,
    };
    let edit = async |command: TimelineCommandDto| {
        let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
        setup
            .core
            .apply(setup.project, revision, vec![command])
            .await
    };
    assert!(matches!(
        edit(TimelineCommandDto::CreateCaptions).await,
        Err(ServiceError::Invalid { .. })
    ));
    let placed = edit(place(0, 0)).await.unwrap();
    assert_eq!(captions(&placed), []);
    let created = edit(TimelineCommandDto::CreateCaptions).await.unwrap();
    assert_eq!(captions(&created), [(0, "Hola".into())]);
    let again = edit(place(0, 5)).await.unwrap();
    assert_eq!(
        captions(&again),
        [(0, "Hola".into()), (5 * second, "Hola".into())]
    );
    let silent = edit(place(30, 0)).await.unwrap();
    assert_eq!(captions(&silent), [(5 * second, "Hola".into())]);
}

#[tokio::test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
async fn editing_five_hundred_clips_stays_fast() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let asset = setup.core.assets(setup.project).await.unwrap()[0].id;
    let frame = contracts::TICKS_PER_SECOND / 30;
    let place = |index: i64| TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 30 * frame,
        track: None,
        at_ticks: index * 30 * frame,
        mode: PlaceMode::Overwrite,
    };
    let mut current = setup.core.snapshot(setup.project).await.unwrap();
    current = setup
        .core
        .apply(
            setup.project,
            current.revision,
            (0..250).map(place).collect(),
        )
        .await
        .unwrap();
    let mut taken = Vec::new();
    for round in 0..40 {
        let clips: Vec<_> = current
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .collect();
        assert_eq!(clips.len(), 500);
        let trim = TimelineCommandDto::Trim {
            clip: clips[round].id,
            edge: ClipEdge::End,
            delta_ticks: -frame,
            style: TrimStyle::Ripple,
        };
        let started = std::time::Instant::now();
        current = setup
            .core
            .apply(setup.project, current.revision, vec![trim])
            .await
            .unwrap();
        taken.push(started.elapsed());
    }
    taken.sort();
    println!("median {:?}, p95 {:?}", taken[20], taken[37]);
    assert!(taken[37] < Duration::from_millis(100));
}

#[tokio::test]
async fn dictation_returns_text_and_reports_a_missing_microphone() {
    let setup = setup(Script::new(false, Vec::new())).await;
    assert!(matches!(
        setup.core.start_dictation().await,
        Err(ServiceError::Unavailable { service, .. }) if service == "microphone"
    ));
    let text = setup.core.finish_dictation().await.unwrap();
    assert_eq!(text, "un reel de Laura");
}

#[tokio::test]
async fn a_look_is_animated_with_keyframes_and_survives_other_changes() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let title = TimelineCommandDto::PlaceTitle {
        text: "Hola".into(),
        at_ticks: 0,
        duration_ticks: 4 * second,
    };
    let placed = core.apply(project, 0, vec![title]).await.unwrap();
    let clip = clips(&placed, TrackType::Video)[0].id;
    let keyframe = |at_ticks, value, curve| TimelineCommandDto::SetKeyframe {
        clip,
        keyframe: KeyframeDto {
            property: LookProperty::Scale,
            at_ticks,
            value,
            curve,
        },
    };
    let animation = vec![
        keyframe(3 * second, 2.0, Curve::Linear),
        keyframe(second, 1.0, Curve::Smooth),
    ];
    let animated = core.apply(project, 1, animation).await.unwrap();
    let shown = clips(&animated, TrackType::Video)[0];
    for tenth in 0..40 {
        let at = tenth * second / 10;
        let expected = domain::Animated::Keyframes(vec![
            domain::Keyframe {
                at: TimeCode::from_ticks(second),
                value: 1.0,
                easing: domain::Easing::Smooth,
            },
            domain::Keyframe {
                at: TimeCode::from_ticks(3 * second),
                value: 2.0,
                easing: domain::Easing::Linear,
            },
        ])
        .sample(TimeCode::from_ticks(at));
        assert!((shown.value_at(LookProperty::Scale, at) - expected).abs() < 1e-4);
    }

    let look = LookDto {
        opacity: 0.5,
        ..shown.look
    };
    let faded = core
        .apply(project, 2, vec![TimelineCommandDto::SetLook { clip, look }])
        .await
        .unwrap();
    assert_eq!(clips(&faded, TrackType::Video)[0].keyframes.len(), 2);

    let outside = keyframe(9 * second, 1.0, Curve::Linear);
    assert!(matches!(
        core.apply(project, 3, vec![outside]).await,
        Err(ServiceError::Invalid { .. })
    ));
    let remove = |at_ticks| TimelineCommandDto::RemoveKeyframe {
        clip,
        property: LookProperty::Scale,
        at_ticks,
    };
    let still = core
        .apply(project, 3, vec![remove(second), remove(3 * second)])
        .await
        .unwrap();
    let still = clips(&still, TrackType::Video)[0];
    assert!(still.keyframes.is_empty() && (still.look.scale - 2.0).abs() < 1e-4);
}

#[tokio::test]
async fn the_format_and_the_music_level_can_be_changed_and_undone() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: contracts::TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = core.apply(project, 0, vec![place]).await.unwrap();
    let music = clips(&placed, TrackType::Audio)[0];
    let lowered = |duck_db| TimelineCommandDto::SetVolume {
        clip: music.id,
        volume: VolumeDto {
            duck_db,
            ..music.volume
        },
    };
    let square = TimelineCommandDto::SetFormat {
        format: FormatDto::Square,
    };
    let edited = core
        .apply(project, 1, vec![square, lowered(12.0)])
        .await
        .unwrap();
    assert_eq!((edited.width, edited.height), FormatDto::Square.size());
    let level = clips(&edited, TrackType::Audio)[0].volume.duck_db;
    assert!((level - 12.0).abs() < 1e-6);
    assert!(core.apply(project, 2, vec![lowered(-5.0)]).await.is_err());
    let undone = core.undo(project).await.unwrap();
    assert_eq!((undone.width, undone.height), FormatDto::Vertical.size());
}

#[tokio::test]
async fn following_a_face_moves_the_picture_and_is_one_undo_step() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 2 * contracts::TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = core.apply(project, 0, vec![place]).await.unwrap();
    let clip = clips(&placed, TrackType::Video)[0].id;
    let followed = core.follow_face(project, clip).await.unwrap();
    let look = clips(&followed, TrackType::Video)[0].look;
    assert!((look.x - 0.632).abs() < 0.01, "{look:?}");
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, placed.tracks);
    let sound = clips(&placed, TrackType::Audio)[0].id;
    assert!(core.follow_face(project, sound).await.is_err());
}

#[tokio::test]
async fn a_draft_from_horizontal_video_is_framed_on_the_face() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let Setup { core, project, .. } = setup(script).await;
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let draft = core.snapshot(project).await.unwrap();
    let look = clips(&draft, TrackType::Video)[0].look;
    assert!((look.x - 0.632).abs() < 0.01, "{look:?}");
    let square = TimelineCommandDto::SetFormat {
        format: FormatDto::Square,
    };
    let square = core
        .apply(project, draft.revision, vec![square])
        .await
        .unwrap();
    let look = clips(&square, TrackType::Video)[0].look;
    assert!((look.x - 0.355).abs() < 0.01, "{look:?}");
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, draft.tracks);
}

struct Written;

impl VideoExporter for Written {
    fn export(&self, _: &ExportRequest, _: &CancelFlag, _: &dyn Fn(f32)) -> Result<(), MediaError> {
        Ok(())
    }
}

#[tokio::test]
async fn five_exports_with_the_same_correction_teach_the_next_draft() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]; 7]);
    let folder = TempDir::new().unwrap();
    let source = folder.path().join("talk.mp4");
    std::fs::write(&source, b"media").unwrap();
    let core = core_with(&folder, script, None, Arc::new(Written));
    let model = AiModelDto {
        connection: AiConnectionDto::Local,
        model: "script".into(),
    };
    let chosen = AiSettingsDto {
        drafts: Some(model.clone()),
        changes: Some(model),
        posts: None,
    };
    core.save_ai_settings(chosen).await.unwrap();
    let mut styles = Vec::new();
    for round in 0..7 {
        let project = core.create("Demo".into()).await.unwrap().id;
        let paths = vec![source.to_string_lossy().into_owned()];
        let job = core.import(project, paths).await.unwrap();
        finish(&core, job).await;
        let asset = core.assets(project).await.unwrap()[0].id;
        let job = core.analyze(project, asset).await.unwrap();
        finish(&core, job).await;
        let job = core.generate_draft(project, brief()).await.unwrap();
        finish(&core, job).await;
        let draft = core.snapshot(project).await.unwrap();
        let caption = clips(&draft, TrackType::Caption)[0];
        let ClipKind::Caption { style, .. } = &caption.kind else {
            panic!("not a caption");
        };
        styles.push(*style);
        if round < 5 {
            let change = TimelineCommandDto::SetCaptionLook {
                clip: caption.id,
                look: CaptionLook::Karaoke,
            };
            core.apply(project, draft.revision, vec![change])
                .await
                .unwrap();
            let output = folder.path().join(format!("{round}.mp4"));
            let output = options(output.to_string_lossy().into_owned());
            let job = core.export(project, output).await.unwrap();
            let state = finish(&core, job).await;
            assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
        }
        if round == 5 {
            let known = core.preferences().await.unwrap();
            assert_eq!((known.len(), known[0].seen, known[0].active), (1, 5, true));
            core.forget_preference(known[0].habit.clone())
                .await
                .unwrap();
        }
    }
    let block = CaptionLook::Block;
    let expected = [
        block,
        block,
        block,
        block,
        block,
        CaptionLook::Karaoke,
        block,
    ];
    assert_eq!(styles, expected);
}

#[tokio::test]
async fn a_saved_design_is_used_by_new_projects_and_can_be_undone() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let style = TextStyleDto {
        accent: [240, 66, 82],
        size: 1.3,
        ..TextStyleDto::default()
    };
    let change = |style| vec![TimelineCommandDto::SetTextStyle { style }];
    let edited = core.apply(project, 0, change(style.clone())).await.unwrap();
    assert_eq!(edited.text_style, style);
    let huge = TextStyleDto {
        size: 9.0,
        ..style.clone()
    };
    assert!(core.apply(project, 1, change(huge)).await.is_err());
    core.save_brand(style.clone()).await.unwrap();
    let new = core.create("Otro".into()).await.unwrap().id;
    assert_eq!(core.snapshot(new).await.unwrap().text_style, style);
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.text_style, TextStyleDto::default());
}

#[tokio::test]
async fn adjustments_masks_color_files_and_track_volumes_are_kept() {
    let Setup {
        core,
        project,
        folder,
    } = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 5 * second,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let adjust = TimelineCommandDto::PlaceAdjustment {
        at_ticks: second,
        duration_ticks: 2 * second,
    };
    let first = core.apply(project, 0, vec![place, adjust]).await.unwrap();
    let layer = clips(&first, TrackType::Video)
        .into_iter()
        .find(|clip| clip.kind == ClipKind::Adjustment)
        .unwrap()
        .id;
    let lut = |path: &Path| TimelineCommandDto::SetLut {
        clip: layer,
        lut: Some(LutDto {
            path: path.to_string_lossy().into_owned(),
            strength: 0.5,
        }),
    };
    let damaged = folder.path().join("damaged.cube");
    std::fs::write(&damaged, "LUT_3D_SIZE 2\n0 0 0\n").unwrap();
    let refused = core.apply(project, 1, vec![lut(&damaged)]).await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));

    let usable = folder.path().join("usable.cube");
    let content = format!("LUT_3D_SIZE 2\n{}", "0.5 0.5 0.5\n".repeat(8));
    std::fs::write(&usable, content).unwrap();
    let mask = Some(MaskDto::new(MaskShapeDto::Ellipse));
    let mut sound = first.tracks.clone();
    sound.retain(|track| track.kind == TrackType::Audio);
    sound[0].gain_db = -6.0;
    let commands = vec![
        lut(&usable),
        TimelineCommandDto::SetMask { clip: layer, mask },
        sound[0].command(),
    ];
    let changed = core.apply(project, 1, commands).await.unwrap();
    let found = clips(&changed, TrackType::Video)
        .into_iter()
        .find(|clip| clip.id == layer)
        .unwrap();
    assert_eq!(found.mask, mask);
    assert!(found.lut.is_some());
    let louder = changed.tracks.iter().find(|track| track.id == sound[0].id);
    assert!((louder.unwrap().gain_db + 6.0).abs() < f32::EPSILON);
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, first.tracks);
}

#[derive(Default)]
struct Writer(Mutex<Vec<(u32, u32, usize)>>);

impl VideoExporter for Writer {
    fn export(
        &self,
        request: &ExportRequest,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        let canvas = request.timeline.canvas();
        let written = (
            canvas.width,
            canvas.height,
            request.timeline.clips().count(),
        );
        self.0.lock().unwrap().push(written);
        std::fs::write(&request.output, b"light").unwrap();
        Ok(())
    }
}

#[tokio::test]
async fn only_large_videos_get_one_light_copy_for_the_preview() {
    let Setup {
        project, folder, ..
    } = setup(Script::new(false, Vec::new())).await;
    let (player, writer) = (Arc::new(FakePlayer::default()), Arc::new(Writer::default()));
    let script = Script::new(false, Vec::new());
    let core = core_with(&folder, script, Some(player.clone()), writer.clone());
    let usual = core.assets(project).await.unwrap()[0].id;
    assert_eq!(core.prepare_preview(project, usual).await.unwrap(), None);

    let source = folder.path().join("large.mp4");
    std::fs::write(&source, b"large media").unwrap();
    let path = source.to_string_lossy().into_owned();
    let job = core.import(project, vec![path]).await.unwrap();
    finish(&core, job).await;
    let assets = core.assets(project).await.unwrap();
    let large = assets.iter().find(|asset| asset.id != usual).unwrap().id;
    core.open(project).unwrap();
    assert_eq!(player.1.load(Ordering::Relaxed), 0);
    let job = core.prepare_preview(project, large).await.unwrap().unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Succeeded { .. }
    ));
    assert_eq!(*writer.0.lock().unwrap(), [(1280, 720, 1)]);
    assert_eq!(player.1.load(Ordering::Relaxed), 1);
    assert_eq!(core.prepare_preview(project, large).await.unwrap(), None);
}

async fn import(setup: &Setup, names: &[&str]) -> Vec<Uuid> {
    let paths = names
        .iter()
        .map(|name| {
            let path = setup.folder.path().join(name);
            std::fs::write(&path, name).unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect();
    let job = setup.core.import(setup.project, paths).await.unwrap();
    match finish(&setup.core, job).await {
        JobState::Succeeded {
            outcome: JobOutcome::AssetsImported { assets },
        } => assets,
        state => panic!("the import must succeed: {state:?}"),
    }
}

async fn multicam(setup: &Setup, names: &[&str]) -> Arc<TimelineDto> {
    let assets = import(setup, names).await;
    let job = setup.core.create_multicam(setup.project, assets).await;
    let state = finish(&setup.core, job.unwrap()).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    setup.core.snapshot(setup.project).await.unwrap()
}

fn seen(timeline: &TimelineDto) -> Vec<(i64, usize)> {
    let mut found: Vec<(i64, usize)> = Vec::new();
    for second in 0..timeline.duration_ticks / contracts::TICKS_PER_SECOND {
        let at = second * contracts::TICKS_PER_SECOND;
        let pictures = timeline
            .tracks
            .iter()
            .filter(|track| track.kind == TrackType::Video);
        let is_seen = |clip: &ClipDto| !clip.disabled && clip.contains(at);
        let shown: Vec<_> = pictures
            .zip(1..)
            .filter(|(track, _)| track.clips.iter().any(is_seen))
            .map(|(_, number)| number)
            .collect();
        assert_eq!(shown.len(), 1, "one camera is seen at second {second}");
        if found.last().is_none_or(|last| last.1 != shown[0]) {
            found.push((second, shown[0]));
        }
    }
    found
}

fn angle(timeline: &TimelineDto, number: usize, at_ticks: i64) -> TimelineCommandDto {
    TimelineCommandDto::SwitchAngle {
        track: timeline.angles_at(at_ticks)[number - 1].track,
        at_ticks,
    }
}

#[tokio::test]
async fn cameras_are_aligned_with_one_sound_in_a_single_step() {
    let setup = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let names = ["cam-2010.mp4", "cam-0.mp4", "sound-1000.wav"];
    let created = multicam(&setup, &names).await;
    assert_eq!(seen(&created), [(0, 2), (3, 1)]);
    for clip in clips(&created, TrackType::Video) {
        let ClipKind::Asset {
            source_start_ticks, ..
        } = clip.kind
        else {
            panic!("a camera plays media");
        };
        let started = clip.start_ticks - source_start_ticks;
        assert!([0, 201 * second / 100].contains(&started), "{started}");
        assert_eq!(clip.start_ticks % created.frame_ticks, 0);
    }
    let heard: Vec<_> = created
        .tracks
        .iter()
        .filter(|track| track.kind == TrackType::Audio && !track.muted)
        .collect();
    assert_eq!(heard.len(), 1);
    let heard = &heard[0].clips;
    assert_eq!(heard[0].start_ticks, 0);
    let end = heard.last().unwrap().start_ticks + heard.last().unwrap().duration_ticks;
    assert_eq!(end, created.duration_ticks);
    assert!(
        heard
            .windows(2)
            .all(|pair| pair[0].start_ticks + pair[0].duration_ticks == pair[1].start_ticks)
    );
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, []);
}

#[tokio::test]
async fn an_angle_is_seen_until_the_next_switch_and_its_cut_can_be_moved() {
    let setup = setup(Script::new(true, vec![])).await;
    let (core, project) = (&setup.core, setup.project);
    let second = contracts::TICKS_PER_SECOND;
    let names = ["cam-0.mp4", "other-0.mp4", "third-0.mp4"];
    let created = multicam(&setup, &names).await;
    let mut current = Arc::clone(&created);
    for (number, at) in [(2, 10), (3, 20), (1, 5), (3, 12)] {
        let command = angle(&current, number, at * second + second / 100);
        current = core
            .apply(project, current.revision, vec![command])
            .await
            .unwrap();
    }
    assert_eq!(seen(&current), [(0, 1), (10, 2), (12, 3)]);
    let again = angle(&current, 3, 13 * second);
    let same = core.apply(project, current.revision, vec![again]).await;
    assert_eq!(same.unwrap().revision, current.revision);

    let right = current.angles_at(12 * second)[1].clip.unwrap().id;
    let roll = TimelineCommandDto::Trim {
        clip: right,
        edge: ClipEdge::Start,
        delta_ticks: 3 * second,
        style: TrimStyle::Roll,
    };
    let rolled = core.apply(project, current.revision, vec![roll]).await;
    let rolled = rolled.unwrap();
    assert_eq!(seen(&rolled), [(0, 1), (10, 2), (15, 3)]);
    assert_eq!(rolled.duration_ticks, created.duration_ticks);

    let removed = TimelineCommandDto::RemoveClips {
        clips: vec![rolled.angles_at(11 * second)[0].clip.unwrap().id],
        ripple: true,
    };
    let shorter = core.apply(project, rolled.revision, vec![removed]).await;
    let shorter = shorter.unwrap();
    assert_eq!(seen(&shorter), [(0, 1), (10, 3)]);
    assert_eq!(shorter.duration_ticks, 55 * second);

    let mut undone = shorter;
    for _ in 0..5 {
        undone = core.undo(project).await.unwrap();
    }
    assert_eq!(undone.tracks, created.tracks);
}

#[tokio::test]
async fn a_second_multicam_reuses_the_tracks_after_the_first() {
    let setup = setup(Script::new(true, vec![])).await;
    let second = contracts::TICKS_PER_SECOND;
    let first = multicam(&setup, &["cam-0.mp4", "other-0.mp4"]).await;
    let both = multicam(&setup, &["new-0.mp4", "extra-3000.mp4"]).await;
    assert_eq!(both.tracks.len(), first.tracks.len());
    assert_eq!(both.duration_ticks, first.duration_ticks + 63 * second);
    assert_eq!(both.angles_at(61 * second), [], "only one camera records");
    assert_eq!(both.angles_at(64 * second).len(), 2);
    let missing = TimelineCommandDto::SwitchAngle {
        track: both.angles_at(64 * second)[1].track,
        at_ticks: 61 * second,
    };
    let refused = setup
        .core
        .apply(setup.project, both.revision, vec![missing])
        .await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
}

#[tokio::test]
async fn recordings_without_a_shared_sound_are_refused_by_name() {
    let setup = setup(Script::new(true, vec![])).await;
    let assets = import(&setup, &["cam-0.mp4", "party.mp4"]).await;
    let alone = setup.core.create_multicam(setup.project, vec![assets[0]]);
    assert!(matches!(alone.await, Err(ServiceError::Invalid { .. })));
    let job = setup.core.create_multicam(setup.project, assets).await;
    let state = finish(&setup.core, job.unwrap()).await;
    assert!(matches!(
        state,
        JobState::Failed { error: ServiceError::Invalid { reason } } if reason.contains("party")
    ));
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(timeline.revision, 0);
}

#[tokio::test]
async fn captions_and_titles_work_over_every_angle() {
    let setup = setup(Script::new(true, vec![])).await;
    let (core, project) = (&setup.core, setup.project);
    let second = contracts::TICKS_PER_SECOND;
    let assets = import(&setup, &["cam-0.mp4", "late-9000.mp4", "third-0.mp4"]).await;
    let analysis = core.analyze(project, assets[0]).await.unwrap();
    finish(core, analysis).await;
    let job = core.create_multicam(project, assets).await.unwrap();
    finish(core, job).await;
    let created = core.snapshot(project).await.unwrap();
    let commands = vec![
        angle(&created, 3, 0),
        TimelineCommandDto::CreateCaptions,
        TimelineCommandDto::PlaceTitle {
            text: "Hola".into(),
            at_ticks: 0,
            duration_ticks: second,
        },
    ];
    let edited = core.apply(project, created.revision, commands).await;
    let edited = edited.unwrap();
    let captions = clips(&edited, TrackType::Caption);
    assert!(matches!(captions[0].kind, ClipKind::Caption { .. }));
    let top = edited
        .tracks
        .iter()
        .rfind(|track| track.kind == TrackType::Video)
        .unwrap();
    assert!(matches!(top.clips[0].kind, ClipKind::Title { .. }));
}
struct Walker;

impl FaceFinder for Walker {
    fn faces(
        &self,
        _: &Asset,
        times: &[TimeCode],
        _: &CancelFlag,
    ) -> Result<Vec<Vec<Face>>, MediaError> {
        let at = |time: &TimeCode| Face {
            x: walked(*time),
            y: 0.4,
            width: 0.1,
        };
        Ok(times.iter().map(|time| vec![at(time)]).collect())
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a test position needs no more than f32 precision"
)]
fn walked(source: TimeCode) -> f32 {
    0.3 + 0.05 * source.as_seconds() as f32
}

fn by_id(timeline: &TimelineDto, id: Uuid) -> &ClipDto {
    let mut video = clips(timeline, TrackType::Video).into_iter();
    video.find(|clip| clip.id == id).unwrap()
}

#[tokio::test]
async fn a_mask_follows_the_face_of_its_clip_until_it_is_stopped() {
    let Setup {
        project, folder, ..
    } = setup(Script::new(true, vec![])).await;
    let script = Script::new(true, vec![]);
    let (writer, walker) = (Arc::new(FakeMedia), Arc::new(Walker));
    let core = core_seeing(&folder, script, None, writer, walker);
    let second = contracts::TICKS_PER_SECOND;
    let place = TimelineCommandDto::PlaceAsset {
        asset: core.assets(project).await.unwrap()[0].id,
        source_start_ticks: 0,
        duration_ticks: 4 * second,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = core.apply(project, 0, vec![place]).await.unwrap();
    let clip = clips(&placed, TrackType::Video)[0].id;
    let sound = clips(&placed, TrackType::Audio)[0].id;
    assert!(core.mask_face(project, sound).await.is_err());

    let followed = core.mask_face(project, clip).await.unwrap();
    let found = by_id(&followed, clip);
    assert_eq!(found.mask.unwrap().shape, MaskShapeDto::Ellipse);
    for tenth in 0..40 {
        let at = tenth * second / 10;
        let expected = walked(TimeCode::from_ticks(at));
        let shown = found.value_at(LookProperty::MaskX, at);
        assert!((shown - expected).abs() < 0.006, "{shown} at {at}");
        assert!((found.value_at(LookProperty::MaskWidth, at) - 0.16).abs() < 1e-3);
    }
    let split = TimelineCommandDto::Split {
        clip,
        at_ticks: second,
    };
    let revision = followed.revision;
    let divided = core.apply(project, revision, vec![split]).await.unwrap();
    let right = clips(&divided, TrackType::Video)[1];
    let shown = right.value_at(LookProperty::MaskX, second);
    assert!((shown - walked(TimeCode::from_ticks(2 * second))).abs() < 0.006);
    core.undo(project).await.unwrap();
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, placed.tracks);

    let followed = core.redo(project).await.unwrap();
    let keep = Some(MaskDto {
        inverted: true,
        ..by_id(&followed, clip).mask.unwrap()
    });
    let inverted = TimelineCommandDto::SetMask { clip, mask: keep };
    let held = TimelineCommandDto::HoldMask {
        clip,
        at_ticks: 2 * second,
    };
    let edited = core.apply(project, followed.revision, vec![inverted]);
    let edited = edited.await.unwrap();
    assert!(by_id(&edited, clip).is_animated(LookProperty::MaskX));
    let stopped = core.apply(project, edited.revision, vec![held]);
    let stopped = stopped.await.unwrap();
    let still = by_id(&stopped, clip);
    assert!(still.keyframes.is_empty() && still.mask.unwrap().inverted);
    let expected = walked(TimeCode::from_ticks(2 * second));
    assert!((still.mask.unwrap().x - expected).abs() < 0.006);
}

#[tokio::test]
async fn an_adjustment_layer_masks_the_face_of_the_video_below() {
    let Setup {
        project, folder, ..
    } = setup(Script::new(true, vec![])).await;
    let script = Script::new(true, vec![]);
    let (writer, walker) = (Arc::new(FakeMedia), Arc::new(Walker));
    let core = core_seeing(&folder, script, None, writer, walker);
    let second = contracts::TICKS_PER_SECOND;
    let place = TimelineCommandDto::PlaceAsset {
        asset: core.assets(project).await.unwrap()[0].id,
        source_start_ticks: second,
        duration_ticks: 6 * second,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let adjust = TimelineCommandDto::PlaceAdjustment {
        at_ticks: second,
        duration_ticks: second,
    };
    let first = core.apply(project, 0, vec![place, adjust]).await.unwrap();
    let video = clips(&first, TrackType::Video);
    let is_layer = |clip: &&&ClipDto| clip.kind == ClipKind::Adjustment;
    let layer = video.iter().find(is_layer).unwrap().id;
    let below = video.iter().find(|clip| clip.id != layer).unwrap().id;
    let changes = vec![
        TimelineCommandDto::SetSpeed {
            clip: below,
            percent: 200.0,
        },
        TimelineCommandDto::SetLook {
            clip: below,
            look: LookDto {
                x: 0.1,
                scale: 0.5,
                rotation_degrees: 90.0,
                ..LookDto::default()
            },
        },
    ];
    let turned = core.apply(project, 1, changes).await.unwrap();
    let followed = core.mask_face(project, layer).await.unwrap();
    let found = by_id(&followed, layer);
    let shown_width = 1920.0 * 1920.0 / 1080.0 * 0.5;
    let shown_height = 1920.0 * 0.5;
    for tenth in 0..10 {
        let at = tenth * second / 10;
        let face = walked(TimeCode::from_ticks(3 * second + 2 * at));
        let close = |property, expected: f32| {
            let value = found.value_at(property, at);
            assert!(
                (value - expected).abs() < 0.01,
                "{property:?} {value} {expected}"
            );
        };
        close(LookProperty::MaskX, 0.6 + 0.1 * shown_height / 1080.0);
        close(
            LookProperty::MaskY,
            0.5 + (face - 0.5) * shown_width / 1920.0,
        );
        close(LookProperty::MaskWidth, 0.21 * shown_width / 1080.0);
        close(LookProperty::MaskHeight, 0.16 * shown_width / 1920.0);
    }
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, turned.tracks);
}

#[tokio::test]
async fn a_mask_over_a_face_stays_on_it_when_the_format_changes() {
    let Setup {
        project, folder, ..
    } = setup(Script::new(true, vec![])).await;
    let script = Script::new(true, vec![]);
    let (writer, walker) = (Arc::new(FakeMedia), Arc::new(Walker));
    let core = core_seeing(&folder, script, None, writer, walker);
    let second = contracts::TICKS_PER_SECOND;
    let place = TimelineCommandDto::PlaceAsset {
        asset: core.assets(project).await.unwrap()[0].id,
        source_start_ticks: 0,
        duration_ticks: 4 * second,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let adjust = TimelineCommandDto::PlaceAdjustment {
        at_ticks: 0,
        duration_ticks: 4 * second,
    };
    let placed = core.apply(project, 0, vec![place, adjust]).await.unwrap();
    let video = clips(&placed, TrackType::Video);
    let is_layer = |clip: &&&ClipDto| clip.kind == ClipKind::Adjustment;
    let layer = video.iter().find(is_layer).unwrap().id;
    let below = video.iter().find(|clip| clip.id != layer).unwrap().id;
    let pan = [(0, 0.3), (3, -0.4)].map(|(at, value)| TimelineCommandDto::SetKeyframe {
        clip: below,
        keyframe: KeyframeDto {
            property: LookProperty::X,
            at_ticks: at * second,
            value,
            curve: Curve::Linear,
        },
    });
    core.apply(project, placed.revision, pan.to_vec())
        .await
        .unwrap();
    core.mask_face(project, layer).await.unwrap();
    for format in [
        FormatDto::Square,
        FormatDto::Horizontal,
        FormatDto::Vertical,
    ] {
        let change = TimelineCommandDto::SetFormat { format };
        let revision = core.snapshot(project).await.unwrap().revision;
        let changed = core.apply(project, revision, vec![change]);
        let changed = changed.await.unwrap();
        let expected = core.mask_face(project, layer).await.unwrap();
        for tenth in 0..40 {
            for property in [
                LookProperty::MaskX,
                LookProperty::MaskY,
                LookProperty::MaskWidth,
                LookProperty::MaskHeight,
            ] {
                let at = tenth * second / 10;
                let value = |timeline| by_id(timeline, layer).value_at(property, at);
                let (shown, face) = (value(&changed), value(&expected));
                assert!(
                    (shown - face).abs() < 0.02,
                    "{format:?} {property:?} {shown} {face}"
                );
            }
        }
    }
}

#[tokio::test]
async fn exporting_several_formats_never_replaces_an_earlier_video() {
    let setup = setup(Script::new(false, vec![vec![clip("c1", 0, 4000), done()]])).await;
    let core = core_with(
        &setup.folder,
        Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]),
        None,
        Arc::new(Writer::default()),
    );
    let job = core.generate_draft(setup.project, brief()).await.unwrap();
    finish(&core, job).await;
    let earlier = setup.folder.path().join("video-9x16.mp4");
    std::fs::write(&earlier, b"earlier").unwrap();
    let output = setup.folder.path().join("video.mp4");
    let wanted = ExportDto {
        formats: vec![FormatDto::Vertical, FormatDto::Square],
        ..options(output.to_string_lossy().into_owned())
    };
    let job = core.export(setup.project, wanted).await.unwrap();
    let state = finish(&core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    assert_eq!(std::fs::read(&earlier).unwrap(), b"earlier");
    for name in ["video-9x16 (2).mp4", "video-1x1.mp4"] {
        assert!(setup.folder.path().join(name).is_file(), "{name}");
    }
}

#[tokio::test]
async fn a_copy_replaces_the_place_of_a_file_only_when_the_first_one_is_gone() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let first = setup.folder.path().join("talk.mp4");
    let copy = setup.folder.path().join("copy.mp4");
    std::fs::copy(&first, &copy).unwrap();
    for expected in [&first, &copy] {
        let path = copy.to_string_lossy().into_owned();
        let job = setup.core.import(setup.project, vec![path]).await.unwrap();
        finish(&setup.core, job).await;
        let assets = setup.core.assets(setup.project).await.unwrap();
        assert_eq!(assets.len(), 1);
        assert_eq!(std::path::Path::new(&assets[0].path), expected);
        std::fs::write(&first, b"another video").unwrap();
    }
}
