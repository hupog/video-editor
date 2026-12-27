#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use bootstrap::{Config, Core, start};
use contracts::{
    ClipDto, ClipKind, Curve, ExportDto, ExportService, ExportSettingsDto, JobId, JobOutcome,
    JobService, JobState, KeyframeDto, LookDto, LookProperty, MediaLibraryService, PlaceMode,
    ProjectService, TICKS_PER_SECOND, TimelineCommandDto, TimelineDto, TimelineService,
};
use domain::SettingsFacts;
use std::path::Path;
use std::time::Instant;
use tempfile::TempDir;
use tokio_stream::StreamExt;
use uuid::Uuid;

const LENGTH: i64 = TICKS_PER_SECOND;

async fn finished(core: &Core, job: JobId) -> JobOutcome {
    let mut updates = core.watch(job).await.unwrap();
    while let Some(status) = updates.next().await {
        match status.state {
            JobState::Succeeded { outcome } => return outcome,
            JobState::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
    panic!("the job ended without a final state")
}

async fn placed(core: &Core, path: &Path) -> (Uuid, TimelineDto) {
    let project = core.create("Demo".into()).await.unwrap().id;
    let path = path.to_string_lossy().into_owned();
    let job = core.import(project, vec![path]).await.unwrap();
    finished(core, job).await;
    let place = TimelineCommandDto::PlaceAsset {
        asset: core.assets(project).await.unwrap()[0].id,
        source_start_ticks: 0,
        duration_ticks: LENGTH,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let timeline = core.apply(project, 0, vec![place]).await.unwrap();
    (project, TimelineDto::clone(&timeline))
}

fn found(timeline: &TimelineDto, wanted: impl Fn(&ClipDto) -> bool) -> &ClipDto {
    let mut clips = timeline.tracks.iter().flat_map(|track| &track.clips);
    clips.find(|clip| wanted(clip)).unwrap()
}

async fn moving_painting(core: &Core, output: &Path) {
    let painting = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pipeline/tests/media/girl-with-a-pearl-earring.jpg");
    let (project, timeline) = placed(core, &painting).await;
    let clip = found(&timeline, |_| true).id;
    let look = LookDto {
        scale: 0.6,
        ..LookDto::default()
    };
    let keyframe = |at_ticks, value| TimelineCommandDto::SetKeyframe {
        clip,
        keyframe: KeyframeDto {
            property: LookProperty::X,
            at_ticks,
            value,
            curve: Curve::Linear,
        },
    };
    let commands = vec![
        TimelineCommandDto::SetLook { clip, look },
        keyframe(0, -0.1),
        keyframe(LENGTH, 0.1),
    ];
    let revision = timeline.revision;
    core.apply(project, revision, commands).await.unwrap();
    let options = ExportDto {
        output: output.to_string_lossy().into_owned(),
        formats: Vec::new(),
        social_loudness: false,
        platform: None,
        settings: ExportSettingsDto::default(),
        subtitles: contracts::SubtitleOutputDto::default(),
    };
    let job = core.export(project, options).await.unwrap();
    finished(core, job).await;
}

#[tokio::test]
async fn the_mask_of_an_adjustment_layer_follows_a_real_detected_face() {
    let folder = TempDir::new().unwrap();
    let core = start(&Config {
        data_dir: folder.path().join("data"),
        speech_model: None,
        ollama_url: String::new(),
        light_copies_limit: u64::MAX,
        facts: SettingsFacts::default(),
    })
    .unwrap();
    let video = folder.path().join("moving.mp4");
    moving_painting(&core, &video).await;

    let (project, timeline) = placed(&core, &video).await;
    let layer = TimelineCommandDto::PlaceAdjustment {
        at_ticks: 0,
        duration_ticks: LENGTH,
    };
    let revision = timeline.revision;
    let timeline = core.apply(project, revision, vec![layer]).await.unwrap();
    let is_layer = |clip: &ClipDto| clip.kind == ClipKind::Adjustment;
    let layer = found(&timeline, is_layer).id;
    let started = Instant::now();
    let followed = core.mask_face(project, layer).await.unwrap();
    println!("one second followed in {:?}", started.elapsed());

    let clip = found(&followed, is_layer);
    let at_start = clip.value_at(LookProperty::MaskX, 0);
    for tenth in 0..10_u8 {
        let at = i64::from(tenth) * TICKS_PER_SECOND / 10;
        let moved = clip.value_at(LookProperty::MaskX, at) - at_start;
        let expected = f32::from(tenth) / 10.0 * 0.2;
        assert!((moved - expected).abs() < 0.015, "{moved} {expected}");
    }
    assert!(clip.keyframes.len() < 40, "{}", clip.keyframes.len());
}
