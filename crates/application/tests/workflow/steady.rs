use super::*;
use contracts::{AttributeGroup, MontageDto, SteadyDto, TICKS_PER_SECOND};
use domain::{CameraMeter, CameraMove, CameraPath, SeenFrame, TimeRange};

#[derive(Default)]
pub(super) struct ShakyCamera {
    measures: AtomicUsize,
    jumps: bool,
    waits: bool,
}

impl CameraMeter for ShakyCamera {
    fn camera_path(
        &self,
        asset: &Asset,
        range: TimeRange,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<CameraPath, MediaError> {
        self.measures.fetch_add(1, Ordering::Relaxed);
        progress(0.5);
        if self.waits {
            while !cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(5));
            }
            return Err(MediaError::Cancelled);
        }
        let step = TimeCode::from_ticks(TICKS_PER_SECOND / 30);
        let far = if self.jumps { 0.2 } else { 0.01 };
        let frames: Vec<_> = (0..range.duration().ticks() / step.ticks())
            .map(|frame| SeenFrame {
                at: range.start() + TimeCode::from_ticks(step.ticks() * frame),
                moved: Some(CameraMove {
                    x: if frame % 8 < 4 { far } else { -far },
                    ..CameraMove::default()
                }),
            })
            .collect();
        CameraPath::new(asset.id, range, (1920, 1080), &frames)
            .ok_or_else(|| MediaError::Unsupported("a test".into()))
    }
}

async fn filmed(camera: Arc<ShakyCamera>) -> (Setup, Uuid) {
    let first = setup(Script::new(true, vec![])).await;
    let media = Arc::new(FakeMedia);
    let ports = Ports {
        camera,
        ..ports(
            &first.folder,
            Script::new(true, vec![]),
            None,
            media.clone(),
            media,
        )
    };
    let setup = Setup {
        core: Core::new(ports),
        ..first
    };
    let asset = setup.core.assets(setup.project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 5 * TICKS_PER_SECOND,
        duration_ticks: 4 * TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = setup.core.apply(setup.project, 0, vec![place]).await;
    let clip = clips(&placed.unwrap(), TrackType::Video)[0].id;
    (setup, clip)
}

async fn stabilised(setup: &Setup, clip: Uuid) -> JobState {
    let job = setup.core.stabilise(setup.project, clip, 50.0).await;
    finish(&setup.core, job.unwrap()).await
}

async fn edited(setup: &Setup, commands: Vec<TimelineCommandDto>) -> Arc<TimelineDto> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let done = setup.core.apply(setup.project, revision, commands).await;
    done.unwrap()
}

fn steady(timeline: &TimelineDto, index: usize) -> Option<SteadyDto> {
    clips(timeline, TrackType::Video)[index].details.steady
}

#[tokio::test]
async fn a_clip_is_steadied_in_one_step_and_its_strength_needs_no_new_measure() {
    let camera = Arc::new(ShakyCamera::default());
    let (setup, clip) = filmed(camera.clone()).await;
    let (core, project) = (&setup.core, setup.project);
    let before = core.snapshot(project).await.unwrap();
    let outcome = JobOutcome::Stabilised {
        is_too_shaky: false,
    };
    assert_eq!(
        stabilised(&setup, clip).await,
        JobState::Succeeded { outcome }
    );
    let done = core.snapshot(project).await.unwrap();
    let own = steady(&done, 0).unwrap();
    assert!(own.is_measured && !own.is_too_shaky && own.zoom_percent > 101.0);
    assert_eq!(core.undo(project).await.unwrap().tracks, before.tracks);
    assert_eq!(core.redo(project).await.unwrap().tracks, done.tracks);

    let strength = |strength_percent| TimelineCommandDto::SetSteadiness {
        clip,
        strength_percent,
    };
    let stronger = edited(&setup, vec![strength(Some(90.0))]).await;
    let own = steady(&stronger, 0).unwrap();
    assert!(own.is_measured && (own.strength_percent - 90.0).abs() < 0.01);
    let off = edited(&setup, vec![strength(None)]).await;
    assert_eq!(steady(&off, 0), None);
    assert!(matches!(
        stabilised(&setup, clip).await,
        JobState::Succeeded { .. }
    ));
    assert_eq!(camera.measures.load(Ordering::Relaxed), 1);
    let wrong = vec![strength(Some(0.0))];
    let revision = core.snapshot(project).await.unwrap().revision;
    assert!(core.apply(project, revision, wrong).await.is_err());
    let sound = clips(&off, TrackType::Audio)[0].id;
    assert!(core.stabilise(project, sound, 50.0).await.is_err());
}

#[tokio::test]
async fn a_longer_clip_says_that_it_must_be_measured_again() {
    let camera = Arc::new(ShakyCamera::default());
    let (setup, clip) = filmed(camera.clone()).await;
    stabilised(&setup, clip).await;
    let longer = TimelineCommandDto::Trim {
        clip,
        edge: contracts::ClipEdge::End,
        delta_ticks: 3 * TICKS_PER_SECOND,
        style: contracts::TrimStyle::Normal,
    };
    let longer = edited(&setup, vec![longer]).await;
    assert!(!steady(&longer, 0).unwrap().is_measured);
    stabilised(&setup, clip).await;
    let again = setup.core.snapshot(setup.project).await.unwrap();
    assert!(steady(&again, 0).unwrap().is_measured);
    assert_eq!(camera.measures.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn a_very_shaky_clip_says_so_and_a_cancelled_measure_changes_nothing() {
    let jumping = ShakyCamera {
        jumps: true,
        ..ShakyCamera::default()
    };
    let (setup, clip) = filmed(Arc::new(jumping)).await;
    let outcome = JobOutcome::Stabilised { is_too_shaky: true };
    assert_eq!(
        stabilised(&setup, clip).await,
        JobState::Succeeded { outcome }
    );
    let waiting = ShakyCamera {
        waits: true,
        ..ShakyCamera::default()
    };
    let (setup, clip) = filmed(Arc::new(waiting)).await;
    let job = setup.core.stabilise(setup.project, clip, 50.0).await;
    let job = job.unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    setup.core.cancel(job).await.unwrap();
    assert_eq!(finish(&setup.core, job).await, JobState::Cancelled);
    let same = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!((steady(&same, 0), same.revision), (None, 1));
}

#[tokio::test]
async fn steadiness_is_copied_and_cleared_with_the_other_settings() {
    let (setup, clip) = filmed(Arc::default()).await;
    stabilised(&setup, clip).await;
    let split = TimelineCommandDto::Split {
        clip,
        at_ticks: 2 * TICKS_PER_SECOND,
    };
    let split = edited(&setup, vec![split]).await;
    let other = clips(&split, TrackType::Video)[1].id;
    assert!(steady(&split, 1).unwrap().is_measured);
    let groups = vec![AttributeGroup::Steady];
    let clear = TimelineCommandDto::Montage {
        edit: MontageDto::ClearAttributes {
            clips: vec![other],
            groups: groups.clone(),
        },
    };
    let cleared = edited(&setup, vec![clear]).await;
    assert!(steady(&cleared, 0).is_some() && steady(&cleared, 1).is_none());
    let content = setup.core.copy(setup.project, vec![clip]).await.unwrap();
    let paste = TimelineCommandDto::Montage {
        edit: MontageDto::PasteAttributes {
            content,
            clips: vec![other],
            groups,
        },
    };
    let pasted = edited(&setup, vec![paste]).await;
    assert!(steady(&pasted, 1).unwrap().is_measured);
}

#[tokio::test]
async fn the_assistant_steadies_a_clip_and_its_face_mask_in_the_same_step() {
    let steadying = json!({
        "refs": ["c1"],
        "changes": [{"property": "stabilise", "value": [60]}]
    });
    let mask = json!({"ref": "c1", "shape": "ellipse", "follow_face": true});
    let calls = vec![
        clip("c1", 0, 4000),
        ("adjust_clips", steadying),
        ("set_mask", mask),
        done(),
    ];
    let setup = setup(Script::new(false, vec![calls])).await;
    let (core, project) = (&setup.core, setup.project);
    let job = core.generate_draft(project, brief()).await.unwrap();
    let state = finish(core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let draft = core.snapshot(project).await.unwrap();
    let own = steady(&draft, 0).unwrap();
    assert!(own.is_measured && (own.strength_percent - 60.0).abs() < 0.01);
    assert!(clips(&draft, TrackType::Video)[0].mask.is_some());
    let empty = core.undo(project).await.unwrap();
    assert!(empty.tracks.is_empty() && !empty.can_undo);
}

#[tokio::test]
async fn a_layer_that_hides_a_face_follows_the_steadied_picture() {
    let (setup, clip) = filmed(Arc::default()).await;
    let layer = TimelineCommandDto::PlaceAdjustment {
        at_ticks: 0,
        duration_ticks: 4 * TICKS_PER_SECOND,
    };
    let placed = edited(&setup, vec![layer]).await;
    let layer = clips(&placed, TrackType::Video)
        .into_iter()
        .find(|own| own.kind == ClipKind::Adjustment)
        .unwrap()
        .id;
    let (core, project) = (&setup.core, setup.project);
    let moments = |timeline: &TimelineDto| {
        let mut all = clips(timeline, TrackType::Video).into_iter();
        all.find(|own| own.id == layer).unwrap().keyframes.len()
    };
    let before = moments(&core.mask_face(project, layer).await.unwrap());
    stabilised(&setup, clip).await;
    let after = moments(&core.mask_face(project, layer).await.unwrap());
    assert!(after > before, "{after} after {before}");
}
