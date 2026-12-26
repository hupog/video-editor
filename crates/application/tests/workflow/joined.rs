use super::brand::complete;
use super::*;
use contracts::{BrandService, SupportService, TICKS_PER_SECOND};

const MINUTE: i64 = 60 * TICKS_PER_SECOND;

struct NoSight;

impl FaceFinder for NoSight {
    fn faces(
        &self,
        _: &Asset,
        _: &[TimeCode],
        _: &CancelFlag,
    ) -> Result<Vec<Vec<Face>>, MediaError> {
        Err(MediaError::Unsupported("the source".into()))
    }
}

fn hidden_face(layer: &str) -> Vec<(&'static str, Value)> {
    vec![
        (
            "arrange",
            json!({"action": "add_adjustment_layer", "at_ms": 1000, "until_ms": 3000}),
        ),
        (
            "set_mask",
            json!({"ref": layer, "shape": "ellipse", "follow_face": true}),
        ),
        ("arrange", json!({"action": "follow_face", "refs": ["c1"]})),
    ]
}

fn adjustment(timeline: &TimelineDto) -> &ClipDto {
    let mut all = timeline.tracks.iter().flat_map(|track| &track.clips);
    all.find(|clip| clip.kind == ClipKind::Adjustment).unwrap()
}

fn succeeded(state: &JobState) {
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
}

#[tokio::test]
async fn a_branded_draft_that_follows_a_face_is_one_step() {
    let mut calls = vec![clip("c1", 0, 4000)];
    calls.extend(hidden_face("x1"));
    let setup = setup(Script::new(false, vec![calls, vec![done()]])).await;
    let (core, project) = (&setup.core, setup.project);
    core.save_brand_kit(complete(core, &setup.folder).await)
        .await
        .unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    succeeded(&finish(core, job).await);
    let draft = core.snapshot(project).await.unwrap();
    assert!(draft.is_branded);
    let layer = adjustment(&draft);
    assert_eq!(layer.start_ticks, MINUTE + TICKS_PER_SECOND);
    assert_eq!(layer.duration_ticks, 2 * TICKS_PER_SECOND);
    let mask = layer.mask.unwrap();
    assert!((mask.x - 0.5).abs() > 0.01 || (mask.y - 0.5).abs() > 0.01);
    let talk = clips(&draft, TrackType::Video)
        .into_iter()
        .find(|clip| clip.start_ticks == MINUTE && clip.look.x.abs() > 0.01);
    assert!(talk.is_some());
    let empty = core.undo(project).await.unwrap();
    assert!(empty.tracks.is_empty() && !empty.can_undo);
}

#[tokio::test]
async fn a_draft_survives_when_faces_cannot_be_searched() {
    let mut calls = vec![clip("c1", 0, 4000)];
    calls.extend(hidden_face("x1"));
    let first = setup(Script::new(false, vec![])).await;
    let core = core_seeing(
        &first.folder,
        Script::new(false, vec![calls, vec![done()]]),
        None,
        Arc::new(FakeMedia),
        Arc::new(NoSight),
    );
    let job = core.generate_draft(first.project, brief()).await.unwrap();
    let state = finish(&core, job).await;
    let JobState::Succeeded {
        outcome: JobOutcome::TimelineEdited { summary, .. },
    } = state
    else {
        panic!("the draft must be kept: {state:?}");
    };
    assert!(summary.contains("No face"), "{summary}");
    let draft = core.snapshot(first.project).await.unwrap();
    assert_eq!(draft.duration_ticks, 4 * TICKS_PER_SECOND);
}

#[tokio::test]
async fn a_change_inside_a_nested_clip_can_follow_a_face_and_remove_the_brand() {
    let mut change = vec![("open_nested", json!({"ref": "c2"}))];
    change.extend(hidden_face("x3"));
    change.push(("set_brand", json!({"shown": false})));
    let turns = vec![vec![clip("c1", 0, 4000), done()], change, vec![done()]];
    let setup = setup(Script::new(false, turns)).await;
    let (core, project) = (&setup.core, setup.project);
    core.save_brand_kit(complete(core, &setup.folder).await)
        .await
        .unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    succeeded(&finish(core, job).await);
    let draft = core.snapshot(project).await.unwrap();
    let mine = draft
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.start_ticks == MINUTE && clip.link_id.is_some())
        .map(|clip| clip.id)
        .collect();
    let nest = vec![TimelineCommandDto::Nest { clips: mine }];
    let nested = core.apply(project, draft.revision, nest).await.unwrap();
    let sequence = nested.nested[0].id;
    let job = core.refine(project, "Tapa la cara".into()).await.unwrap();
    succeeded(&finish(core, job).await);
    let changed = core.snapshot(project).await.unwrap();
    assert!(!changed.is_branded);
    assert_eq!(changed.duration_ticks, 4 * TICKS_PER_SECOND);
    let opened = changed.opened(sequence).unwrap();
    let layer = adjustment(&opened);
    assert_eq!(layer.start_ticks, TICKS_PER_SECOND);
    assert!((layer.mask.unwrap().y - 0.5).abs() > 0.01);
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, nested.tracks);
    assert_eq!(undone.nested, nested.nested);
}

#[tokio::test]
async fn a_mask_covers_the_face_where_the_followed_picture_leaves_it() {
    let turns = vec![
        vec![clip("c1", 0, 4000), done()],
        hidden_face("x1"),
        vec![done()],
    ];
    let setup = setup(Script::new(false, turns)).await;
    let (core, project) = (&setup.core, setup.project);
    let job = core.generate_draft(project, brief()).await.unwrap();
    succeeded(&finish(core, job).await);
    let draft = core.snapshot(project).await.unwrap();
    let talk = clips(&draft, TrackType::Video)[0].id;
    let look = LookDto::default();
    let centered = vec![TimelineCommandDto::SetLook { clip: talk, look }];
    core.apply(project, draft.revision, centered).await.unwrap();
    let job = core.refine(project, "Tapa la cara".into()).await.unwrap();
    succeeded(&finish(core, job).await);
    let refined = core.snapshot(project).await.unwrap();
    assert!(by_id(&refined, talk).look.x > 0.1);
    let placed = adjustment(&refined).mask.unwrap();
    let again = core
        .mask_face(project, adjustment(&refined).id)
        .await
        .unwrap();
    let expected = adjustment(&again).mask.unwrap();
    assert!(
        (placed.x - expected.x).abs() < 0.01,
        "{} is not {}",
        placed.x,
        expected.x
    );
}

#[tokio::test]
async fn freeing_space_never_touches_the_files_of_the_brand() {
    let setup = setup(Script::new(false, vec![])).await;
    let core = &setup.core;
    core.save_brand_kit(complete(core, &setup.folder).await)
        .await
        .unwrap();
    let kept = || {
        let found = std::fs::read_dir(setup.folder.path().join("brand")).unwrap();
        let mut names: Vec<_> = found.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let before = kept();
    assert_eq!(before.len(), 4);
    assert_eq!(core.unused_web_media().await.unwrap(), []);
    let mut ids = Vec::new();
    for name in &before {
        let name = name.to_string_lossy();
        ids.push(format!("brand/{name}"));
        ids.push(format!("{}/../../brand/{name}", setup.project));
    }
    core.remove_web_media(ids).await.unwrap();
    core.empty_light_copies().await.unwrap();
    core.tidy();
    assert_eq!(kept(), before);
}
