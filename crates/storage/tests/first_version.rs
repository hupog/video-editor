#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    AssetCatalog, EditCommand, History, HistoryChange, Origin, ProjectRepository,
    SettingsRepository, TimeCode, Timeline, TransitionKind,
};
use rusqlite::Connection;
use std::path::Path;
use storage::SqliteRepository;

const LIBRARY: &str = include_str!("data/first-version.sql");

fn first_library(folder: &Path) -> SqliteRepository {
    let path = folder.join("projects.sqlite");
    let saved = Connection::open(&path).unwrap();
    saved.execute_batch(LIBRARY).unwrap();
    drop(saved);
    SqliteRepository::open(&path).unwrap()
}

fn shape(timeline: &Timeline) -> Vec<(String, usize)> {
    let tracks = timeline.tracks().iter();
    tracks
        .map(|track| (track.name.clone(), track.clips.len()))
        .collect()
}

#[test]
fn a_library_of_the_first_version_opens_with_its_projects_media_and_undo() {
    let folder = tempfile::tempdir().unwrap();
    let library = first_library(folder.path());
    let project = library.list().unwrap().remove(0);
    assert_eq!(project.name, "Reel de otoño");
    let stored = library.load(project.id).unwrap();
    let saved = stored.timeline.clone();
    let clips = [("V1", 4), ("A1", 2), ("Subtítulos", 1)];
    assert_eq!(
        shape(&saved),
        clips.map(|(name, count)| (name.into(), count))
    );
    let moved = &saved.tracks()[0].clips[2];
    let enters = moved.transition_in.unwrap();
    assert_eq!(enters.kind, TransitionKind::SlideLeft);
    assert!((moved.transform.scale.sample(TimeCode::from_millis(900)) - 1.4).abs() < 1e-6);
    assert!((moved.color.exposure - 0.3).abs() < 1e-6 && moved.effects.is_empty());
    assert!(saved.tracks()[1].state.muted);

    let mut history = History::restore(
        stored.timeline,
        stored.revision,
        stored.steps,
        stored.cursor,
    );
    let mut steps = 0;
    while history.undo() {
        steps += 1;
    }
    assert_eq!((steps, history.timeline().tracks().len()), (5, 0));
    for _ in 0..steps {
        assert!(history.redo());
    }
    assert_eq!(**history.timeline(), saved);
    assert!(history.redo());
    assert_eq!(history.timeline().canvas().height, 1080);
}

#[test]
fn a_project_of_the_first_version_can_be_changed_and_its_settings_stay() {
    let folder = tempfile::tempdir().unwrap();
    let library = first_library(folder.path());
    let project = library.list().unwrap().remove(0).id;
    let asset = library.assets(project).unwrap().remove(0);
    let analysis = library.analysis(asset.id).unwrap().unwrap();
    assert_eq!(analysis.transcript.segments[0].words[1].text, "mundo");
    assert_eq!((analysis.scene_cuts.len(), analysis.beats), (1, None));
    assert_eq!(library.profile().unwrap().unwrap().notes, "cercano");
    assert!(!library.cloud_consent().unwrap());
    let choices = library.ai_choices().unwrap().unwrap();
    assert_eq!(choices.drafts.unwrap().model, "sonnet");
    assert_eq!(
        library.last_brief(project).unwrap().unwrap().text,
        "un reel"
    );

    let stored = library.load(project).unwrap();
    let mut history = History::restore(
        stored.timeline,
        stored.revision,
        stored.steps,
        stored.cursor,
    );
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    let expected = history.revision();
    let at = TimeCode::from_millis(1000);
    let cut = [EditCommand::SplitAll { at }];
    let (forward, backward) = history.apply(&cut, &catalog).unwrap().unwrap();
    let change = HistoryChange::Applied {
        forward: Box::new(forward),
        backward: Box::new(backward),
        origin: Origin::User,
    };
    library
        .commit(
            project,
            expected,
            history.timeline(),
            history.cursor(),
            &change,
        )
        .unwrap();
    let again = library.load(project).unwrap().timeline;
    assert_eq!(again, **history.timeline());
    assert_eq!(again.tracks()[0].clips.len(), 5);
}
