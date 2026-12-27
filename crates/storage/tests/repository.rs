#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Analysis, Asset, AssetCatalog, AssetId, Canvas, Credit, EditCommand, History, HistoryChange,
    LicenseTerms, MediaInfo, MediaKind, Origin, Project, ProjectId, ProjectRepository, Revision,
    SequenceId, SettingsRepository, StorageError, TimeCode, Timeline, TrackId, TrackKind,
};
use storage::SqliteRepository;

fn new_project(repository: &SqliteRepository) -> (Project, Timeline) {
    let project = Project {
        id: ProjectId::generate(),
        name: "Reel de otoño".into(),
    };
    let timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    repository.create(&project, &timeline).unwrap();
    (project, timeline)
}

fn add_track(name: &str) -> EditCommand {
    EditCommand::AddTrack {
        id: TrackId::generate(),
        kind: TrackKind::Video,
        name: name.into(),
        index: 0,
    }
}

fn edit(repository: &SqliteRepository, id: ProjectId, history: &mut History, name: &str) {
    let expected = history.revision();
    let (forward, backward) = history
        .apply(&[add_track(name)], &AssetCatalog::new())
        .unwrap()
        .unwrap();
    let change = HistoryChange::Applied {
        forward: Box::new(forward),
        backward: Box::new(backward),
        origin: Origin::User,
    };
    repository
        .commit(id, expected, history.timeline(), history.cursor(), &change)
        .unwrap();
}

fn reload(repository: &SqliteRepository, id: ProjectId) -> History {
    let stored = repository.load(id).unwrap();
    History::restore(
        stored.timeline,
        stored.revision,
        stored.steps,
        stored.cursor,
    )
}

#[test]
fn a_long_history_keeps_its_order() {
    const EDITS: usize = 300;
    let repository = SqliteRepository::in_memory().unwrap();
    let (project, _) = new_project(&repository);
    let mut history = reload(&repository, project.id);
    let mut seen = vec![history.timeline().clone()];
    for number in 0..EDITS {
        edit(&repository, project.id, &mut history, &number.to_string());
        seen.push(history.timeline().clone());
    }
    let mut restored = reload(&repository, project.id);
    for before in seen.iter().rev() {
        assert_eq!(restored.timeline(), before);
        restored.undo();
    }
    for after in &seen[1..] {
        assert!(restored.redo());
        assert_eq!(restored.timeline(), after);
    }
    assert!(!restored.redo());
}

#[test]
fn undo_history_survives_reopening_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("library.db");
    let repository = SqliteRepository::open(&path).unwrap();
    let (project, original) = new_project(&repository);
    let mut history = reload(&repository, project.id);
    edit(&repository, project.id, &mut history, "uno");
    edit(&repository, project.id, &mut history, "dos");
    let expected = history.revision();
    history.undo();
    repository
        .commit(
            project.id,
            expected,
            history.timeline(),
            history.cursor(),
            &HistoryChange::CursorMoved,
        )
        .unwrap();
    drop(repository);

    let mut restored = reload(&SqliteRepository::open(&path).unwrap(), project.id);
    assert_eq!(restored.timeline(), history.timeline());
    assert_eq!(restored.revision(), Revision(3));
    assert!(restored.redo());
    assert_eq!(restored.timeline().tracks().len(), 2);
    assert!(restored.undo() && restored.undo());
    assert_eq!(**restored.timeline(), original);
}

#[test]
fn editing_after_an_undo_discards_the_redo_steps() {
    let repository = SqliteRepository::in_memory().unwrap();
    let (project, _) = new_project(&repository);
    let mut history = reload(&repository, project.id);
    edit(&repository, project.id, &mut history, "uno");
    let expected = history.revision();
    history.undo();
    repository
        .commit(
            project.id,
            expected,
            history.timeline(),
            history.cursor(),
            &HistoryChange::CursorMoved,
        )
        .unwrap();
    edit(&repository, project.id, &mut history, "otro");
    let restored = reload(&repository, project.id);
    assert!(!restored.can_redo());
    assert_eq!(restored.timeline().tracks()[0].name, "otro");
}

#[test]
fn a_stale_writer_is_refused() {
    let repository = SqliteRepository::in_memory().unwrap();
    let (project, timeline) = new_project(&repository);
    let write = || {
        let change = HistoryChange::CursorMoved;
        repository.commit(project.id, Revision(0), &timeline, 0, &change)
    };
    write().unwrap();
    assert!(matches!(write(), Err(StorageError::Stale(Revision(0)))));
}

#[test]
fn importing_the_same_content_twice_reuses_the_asset_and_its_analysis() {
    let repository = SqliteRepository::in_memory().unwrap();
    let (first, _) = new_project(&repository);
    let (second, _) = new_project(&repository);
    let asset = |path: &str| Asset {
        id: AssetId::generate(),
        path: path.into(),
        content_hash: "abc".into(),
        info: MediaInfo {
            kind: MediaKind::Video,
            duration: Some(TimeCode::from_millis(5000)),
            width: 1920,
            height: 1080,
            rotation_degrees: 90,
            frame_rate: None,
            has_audio: true,
            is_hdr: true,
        },
    };
    let id = repository.add_asset(first.id, &asset("a.mp4")).unwrap();
    repository.save_analysis(id, &Analysis::default()).unwrap();
    let again = repository.add_asset(second.id, &asset("b.mp4")).unwrap();
    assert_eq!(id, again);
    assert!(repository.analysis(again).unwrap().is_some());
    let stored = repository.assets(second.id).unwrap();
    assert_eq!(stored[0].path.to_str(), Some("b.mp4"));
    assert_eq!(stored[0].info.rotation_degrees, 90);
}

#[test]
fn missing_projects_are_reported() {
    let repository = SqliteRepository::in_memory().unwrap();
    assert!(matches!(
        repository.load(ProjectId::generate()),
        Err(StorageError::NotFound)
    ));
}

#[test]
fn several_programs_can_open_a_new_database_at_once() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("projects.sqlite");
    std::thread::scope(|scope| {
        let openings: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| SqliteRepository::open(&path).is_ok()))
            .collect();
        for opening in openings {
            assert!(opening.join().unwrap());
        }
    });
}

#[test]
fn the_credit_of_a_file_survives_and_files_without_one_have_none() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("projects.sqlite");
    let credit = Credit {
        title: "Olas".into(),
        author: "Ana".into(),
        license: "CC BY 4.0".into(),
        license_url: "https://creativecommons.org/licenses/by/4.0".into(),
        origin_url: "https://example.org/olas".into(),
        terms: LicenseTerms::Attribution,
    };
    let first = SqliteRepository::open(&path).unwrap();
    first.save_credit("abc", &credit).unwrap();
    drop(first);
    let second = SqliteRepository::open(&path).unwrap();
    assert_eq!(second.credit("abc").unwrap(), Some(credit));
    assert_eq!(second.credit("other").unwrap(), None);
}
