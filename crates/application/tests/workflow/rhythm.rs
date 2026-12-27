use super::*;
use contracts::{BeatsDto, PausesDto, RhythmService};

fn placed(asset: Uuid, source: i64, (at, length): (i64, i64)) -> TimelineCommandDto {
    let second = contracts::TICKS_PER_SECOND;
    TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: source * second,
        duration_ticks: length * second / 10,
        track: None,
        at_ticks: at * second / 10,
        mode: PlaceMode::Overwrite,
    }
}

async fn apply(setup: &Setup, commands: Vec<TimelineCommandDto>) -> Arc<TimelineDto> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let applied = setup.core.apply(setup.project, revision, commands).await;
    applied.unwrap()
}

async fn cut_with_music(setup: &Setup) -> Arc<TimelineDto> {
    let song = import(setup, &["song.wav"]).await[0];
    let film = setup.core.assets(setup.project).await.unwrap()[0].id;
    apply(
        setup,
        vec![placed(film, 10, (0, 11)), placed(film, 20, (11, 15))],
    )
    .await;
    let kind = TrackType::Audio;
    let timeline = apply(setup, vec![TimelineCommandDto::AddTrack { kind }]).await;
    let mut music = placed(song, 1, (0, 20));
    if let TimelineCommandDto::PlaceAsset { track, .. } = &mut music {
        *track = timeline.tracks.last().map(|track| track.id);
    }
    apply(setup, vec![music]).await
}

fn starts(timeline: &TimelineDto, kind: TrackType) -> Vec<i64> {
    let clips = clips(timeline, kind).into_iter();
    clips
        .map(|clip| clip.start_ticks * 10 / contracts::TICKS_PER_SECOND)
        .collect()
}

#[tokio::test]
async fn cuts_go_to_the_beat_in_one_undo_step_also_inside_a_nested_clip() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let (core, project) = (&setup.core, setup.project);
    let timeline = cut_with_music(&setup).await;
    assert_eq!(starts(&timeline, TrackType::Video), [0, 11]);
    let all: Vec<_> = timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id)
        .collect();
    let first = clips(&timeline, TrackType::Video)[0].id;
    let cut = core.cut_on_beat(project, vec![first]).await.unwrap();
    assert_eq!(starts(&cut, TrackType::Video), [0, 10]);
    assert_eq!(cut.revision, timeline.revision + 1);
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, timeline.tracks);

    apply(&setup, vec![TimelineCommandDto::Nest { clips: all }]).await;
    let inside = core.cut_on_beat(project, vec![first]).await.unwrap();
    let opened = inside.opened(inside.nested[0].id).unwrap();
    assert_eq!(starts(&opened, TrackType::Video), [0, 10]);
}

#[tokio::test]
async fn beats_of_an_older_analysis_are_measured_once_and_kept() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let song = import(&setup, &["song.wav"]).await[0];
    let job = setup.core.analyze(setup.project, song).await.unwrap();
    finish(&setup.core, job).await;
    let found = setup.core.beats(setup.project, song).await.unwrap();
    assert_eq!((found.tempo, found.at_ticks.len()), (Some(120.0), 120));
    let storage = SqliteRepository::open(&setup.folder.path().join("db.sqlite")).unwrap();
    let stored = domain::ProjectRepository::analysis(&storage, AssetId::from_uuid(song));
    assert_eq!(stored.unwrap().unwrap().beats.unwrap().len(), 120);
    let talk = setup.core.assets(setup.project).await.unwrap()[0].id;
    let nothing = setup.core.beats(setup.project, talk).await.unwrap();
    assert_eq!(nothing, BeatsDto::default());
}

#[tokio::test]
async fn nothing_is_removed_from_a_talk_without_fillers_or_from_an_older_revision() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let (core, project) = (&setup.core, setup.project);
    let film = core.assets(project).await.unwrap()[0].id;
    let timeline = apply(&setup, vec![placed(film, 1, (0, 40))]).await;
    let both = PausesDto::default();
    let found = core.find_pauses(project, Vec::new(), both).await.unwrap();
    assert_eq!((found.revision, found.fillers()), (timeline.revision, 0));
    let refused = core.remove_pauses(project, found.revision, Vec::new(), both);
    assert!(matches!(refused.await, Err(ServiceError::Invalid { .. })));
    let old = core.remove_pauses(project, found.revision - 1, Vec::new(), both);
    assert!(matches!(old.await, Err(ServiceError::Conflict { .. })));
    let unknown = core.find_pauses(project, vec![Uuid::now_v7()], both);
    assert!(matches!(unknown.await, Err(ServiceError::NotFound { .. })));
}

#[tokio::test]
async fn the_assistant_puts_music_that_is_one_undo_step_with_the_draft() {
    let turns = vec![vec![
        clip("c1", 0, 4000),
        ("set_music", json!({"asset_ref": "m1"})),
        done(),
    ]];
    let script = Script::new(false, turns);
    let setup = setup(Arc::clone(&script)).await;
    let song = import(&setup, &["song.wav"]).await[0];
    let job = setup.core.generate_draft(setup.project, brief()).await;
    let state = finish(&setup.core, job.unwrap()).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let ChatMessage::User(sent) = script.seen.lock().unwrap()[0].messages[0].clone() else {
        panic!("the first message is the request");
    };
    assert!(
        sent.contains("Music m1: song.wav (3000 ms), 120 BPM"),
        "{sent}"
    );
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    let is_song = |clip: &&&ClipDto| matches!(clip.kind, ClipKind::Asset { asset_id, .. } if asset_id == song);
    assert_eq!(
        clips(&timeline, TrackType::Audio)
            .iter()
            .filter(is_song)
            .count(),
        1
    );
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.duration_ticks, 0);
}
