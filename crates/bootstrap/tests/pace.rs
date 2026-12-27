#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use bootstrap::{Config, Core, start, start_with_player};
use contracts::{
    BrandService, JobService, MediaLibraryService, PlaybackService, ProjectService, RhythmService,
    SettingsService, SupportService, TICKS_PER_SECOND, TimelineService,
};
use domain::{
    Analysis, Asset, AssetCatalog, AssetId, Canvas, Clip, ClipId, Content, Edge, EditCommand,
    Encoding, FrameRate, History, HistoryChange, MediaInfo, MediaKind, Origin, Placement, Project,
    ProjectId, ProjectRepository, Revision, SequenceId, SettingsFacts, Speed, TimeCode, TimeRange,
    Timeline, TrackId, TrackKind, Transcript, TranscriptSegment, TranscriptWord, TrimMode,
};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use storage::SqliteRepository;
use tempfile::TempDir;
use tokio::task::JoinSet;
use tokio_stream::StreamExt;

const PROJECTS: usize = 300;
const VIDEOS: usize = 12;
const CLIPS: i64 = 500;
const EDITS: usize = 1500;
const SEGMENTS: i64 = 400;

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn config(folder: &Path) -> Config {
    Config {
        data_dir: folder.to_owned(),
        speech_model: None,
        ollama_url: "http://localhost:1".into(),
        light_copies_limit: 20_000_000_000,
        facts: SettingsFacts::default(),
    }
}

fn video(folder: &Path, number: usize) -> Asset {
    let path = folder.join(format!("Entrevista {number}.mp4"));
    std::fs::write(&path, [0]).unwrap();
    Asset {
        id: AssetId::generate(),
        path,
        content_hash: format!("{:064x}", number + (std::process::id() as usize)),
        info: MediaInfo {
            kind: MediaKind::Video,
            duration: Some(ms(1_800_000)),
            width: 1920,
            height: 1080,
            rotation_degrees: 0,
            frame_rate: None,
            has_audio: true,
            is_hdr: false,
        },
    }
}

fn spoken() -> Analysis {
    let range = |from: i64, length| TimeRange::new(ms(from), ms(from + length)).unwrap();
    let word = |start| TranscriptWord {
        text: "palabra".into(),
        range: range(start, 300),
    };
    let segments = (0..SEGMENTS).map(|index| {
        let start = index * 4000;
        TranscriptSegment {
            text: "una frase dicha en el vídeo ".repeat(3),
            range: range(start, 3900),
            words: (0..12).map(|place| word(start + place * 320)).collect(),
        }
    });
    Analysis {
        transcript: Transcript {
            language: "es".into(),
            segments: segments.collect(),
        },
        ..Analysis::default()
    }
}

fn clips(assets: &[Asset], count: i64) -> Vec<EditCommand> {
    let track = TrackId::generate();
    let clip = |index: i64, asset: &Asset| {
        let content = Content::Asset {
            asset_id: asset.id,
            source_start: ms(index * 1000),
            speed: Speed::NORMAL,
        };
        let clip = Clip::new(ClipId::generate(), ms(index * 2000), ms(2000), content);
        (track, clip)
    };
    let every = (0..count).zip(assets.iter().cycle());
    vec![
        EditCommand::AddTrack {
            id: track,
            kind: TrackKind::Video,
            name: "V1".into(),
            index: 0,
        },
        EditCommand::AddClips {
            clips: every.map(|(index, asset)| clip(index, asset)).collect(),
            placement: Placement::Strict,
        },
    ]
}

struct Saved<'a> {
    storage: &'a SqliteRepository,
    id: ProjectId,
    history: History,
    catalog: AssetCatalog,
}

impl Saved<'_> {
    fn edit(&mut self, commands: &[EditCommand]) {
        let expected = self.history.revision();
        let step = self.history.apply(commands, &self.catalog).unwrap();
        let (forward, backward) = step.unwrap();
        let change = HistoryChange::Applied {
            forward: Box::new(forward),
            backward: Box::new(backward),
            origin: Origin::User,
        };
        let (timeline, cursor) = (self.history.timeline(), self.history.cursor());
        self.storage
            .commit(self.id, expected, timeline, cursor, &change)
            .unwrap();
    }
}

fn project<'a>(storage: &'a SqliteRepository, name: String, assets: &[Asset]) -> Saved<'a> {
    let id = ProjectId::generate();
    let timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    storage.create(&Project { id, name }, &timeline).unwrap();
    for asset in assets {
        storage.add_asset(id, asset).unwrap();
    }
    Saved {
        storage,
        id,
        history: History::new(timeline, Revision(0)),
        catalog: assets
            .iter()
            .map(|asset| (asset.id, asset.facts()))
            .collect(),
    }
}

fn long_project(folder: &Path) -> ProjectId {
    let storage = SqliteRepository::open(&config(folder).database()).unwrap();
    let videos: Vec<_> = (0..VIDEOS).map(|number| video(folder, number)).collect();
    let mut saved = project(&storage, "Largo".into(), &videos);
    for asset in &videos {
        storage.save_analysis(asset.id, &spoken()).unwrap();
    }
    saved.edit(&clips(&videos, CLIPS));
    let every: Vec<_> = saved
        .history
        .timeline()
        .clips()
        .map(|(_, clip)| clip.id)
        .collect();
    for (index, clip) in every.into_iter().cycle().take(EDITS).enumerate() {
        let half = index / usize::try_from(CLIPS).unwrap() % 2 == 0;
        saved.edit(&[if index % 10 == 0 {
            EditCommand::Trim {
                clip,
                edge: Edge::End,
                delta: ms(if half { -100 } else { 100 }),
                mode: TrimMode::Ripple,
            }
        } else {
            EditCommand::SetDisabled {
                clips: vec![clip],
                disabled: half,
            }
        }]);
    }
    saved.id
}

fn timed<T>(label: &str, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = work();
    println!("{label}: {:?}", started.elapsed());
    result
}

async fn waited<T>(label: &str, work: impl Future<Output = T>) -> T {
    let started = Instant::now();
    let result = work.await;
    println!("{label}: {:?}", started.elapsed());
    result
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
async fn the_first_view_has_its_data_soon_with_many_projects() {
    let folder = TempDir::new().unwrap();
    let root = folder.path();
    let light = root.join("light-copies");
    std::fs::create_dir_all(&light).unwrap();
    {
        let storage = SqliteRepository::open(&config(root).database()).unwrap();
        let videos: Vec<_> = (0..VIDEOS).map(|number| video(root, number)).collect();
        for number in 0..PROJECTS {
            let mut saved = project(&storage, format!("Vídeo {number}"), &videos);
            saved.edit(&clips(&videos, 100));
        }
        for number in 0..200 {
            std::fs::write(light.join(format!("{number:064x}.mp4")), [0]).unwrap();
        }
    }
    let started = Instant::now();
    let config = config(root);
    let (core, _surface) = timed("composition root", || start_with_player(&config)).unwrap();
    assert_eq!(waited("list", core.list()).await.unwrap().len(), PROJECTS);
    waited("profile", core.profile()).await.unwrap();
    waited("preferences", core.preferences()).await.unwrap();
    waited("assistants", core.ai_settings()).await.unwrap();
    waited("brand", core.brand()).await.unwrap();
    println!("data of the first view: {:?}", started.elapsed());
    waited("graphics", core.graphics()).await.unwrap();
    waited("space", core.space()).await.unwrap();
    waited("calls", core.ai_calls()).await.unwrap();
    waited("unused media", core.unused_web_media())
        .await
        .unwrap();
}

async fn opened(core: &Core, id: uuid::Uuid) -> Duration {
    let started = Instant::now();
    timed("open for the player", || core.open(id)).unwrap();
    let snapshot = waited("timeline", core.snapshot(id)).await.unwrap();
    assert_eq!(snapshot.tracks[0].clips.len(), 500);
    let assets = waited("material", core.assets(id)).await.unwrap();
    assert!(assets.len() == VIDEOS && assets.iter().all(|asset| asset.analyzed));
    started.elapsed()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
async fn a_long_project_is_opened_soon() {
    let folder = TempDir::new().unwrap();
    let id = *timed("writing the project", || long_project(folder.path())).as_uuid();
    let core = start(&config(folder.path())).unwrap();
    let database = config(folder.path()).database();
    println!("{} bytes of projects", database.metadata().unwrap().len());
    println!("first time: {:?}", opened(&core, id).await);
    println!("again: {:?}", opened(&core, id).await);
    let asset = core.assets(id).await.unwrap()[0].id;
    assert!(
        waited("missing beats", core.beats(id, asset))
            .await
            .is_err()
    );
}

fn written_video(path: &Path, seconds: usize) {
    let (width, height) = (1920, 1080);
    let format = VideoFormat {
        width: 1920,
        height: 1080,
        frame_rate: FrameRate::FPS_30,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(path, format).unwrap();
    let chroma = vec![128; width * height / 2];
    for frame in 0..seconds * 30 {
        let row = |y: usize| (0..width).map(move |x| u8::try_from((x + y + frame) % 200).unwrap());
        let luma: Vec<_> = (0..height).flat_map(row).collect();
        let picture = Nv12 {
            luma: &luma,
            chroma: &chroma,
            stride: width,
        };
        writer.write_video(&picture).unwrap();
        writer.write_audio(&[[0.1; 2]; 1600]).unwrap();
    }
    writer.finish().unwrap();
}

fn measured_videos(folder: &Path) -> Vec<String> {
    let given = std::env::var_os("MEASURED_VIDEOS").map(PathBuf::from);
    let from = given.unwrap_or_else(|| {
        for number in 0..4 {
            written_video(&folder.join(format!("{number}.mp4")), 20);
        }
        folder.to_owned()
    });
    let found = std::fs::read_dir(from).unwrap();
    let paths = found.map(|entry| entry.unwrap().path());
    paths
        .filter(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
async fn the_pictures_and_sounds_of_a_project_are_ready_soon() {
    let folder = TempDir::new().unwrap();
    let videos = measured_videos(folder.path());
    let core = start(&config(&folder.path().join("data"))).unwrap();
    let project = core.create("Demo".into()).await.unwrap().id;
    let job = core.import(project, videos).await.unwrap();
    let mut updates = core.watch(job).await.unwrap();
    while !updates.next().await.unwrap().state.is_final() {}
    let assets = core.assets(project).await.unwrap();
    let started = Instant::now();
    let (mut pictures, mut sounds) = (JoinSet::new(), JoinSet::new());
    for asset in assets {
        let step = (asset.duration_ticks.unwrap() - TICKS_PER_SECOND) / 40;
        for index in 0..40 {
            let core = core.clone();
            pictures.spawn(async move {
                let found = core.thumbnail(project, asset.id, step * index).await;
                found.map(|_| started.elapsed())
            });
        }
        let core = core.clone();
        sounds.spawn(async move {
            let found = core.waveform(project, asset.id).await;
            found.map(|_| started.elapsed())
        });
    }
    let (pictures, sounds) = tokio::join!(pictures.join_all(), sounds.join_all());
    let ready = |found: Vec<contracts::Result<Duration>>| {
        let every = found.into_iter().map(Result::unwrap);
        every.max().unwrap()
    };
    println!("last picture {:?}", ready(pictures));
    println!("last sound {:?}", ready(sounds));
}
