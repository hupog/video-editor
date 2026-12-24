#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    AssetCatalog, Canvas, EditCommand, History, HistoryChange, Origin, Project, ProjectId,
    ProjectRepository, SequenceId, Timeline, TrackId, TrackKind,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use storage::SqliteRepository;

const DATABASE: &str = "VIDEO_EDITOR_CRASH_TEST_DATABASE";

#[test]
fn killing_the_process_keeps_every_confirmed_edit() {
    if let Ok(path) = std::env::var(DATABASE) {
        edit_forever(&path);
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("library.db");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--nocapture",
            "killing_the_process_keeps_every_confirmed_edit",
        ])
        .env(DATABASE, &path)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let confirmed = lines
        .by_ref()
        .map_while(Result::ok)
        .filter_map(|line| line.strip_prefix("confirmed ")?.parse::<u64>().ok())
        .find(|revision| *revision == 100)
        .unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    let confirmed = lines
        .map_while(Result::ok)
        .filter_map(|line| line.strip_prefix("confirmed ")?.parse::<u64>().ok())
        .last()
        .unwrap_or(confirmed);

    let repository = SqliteRepository::open(&path).unwrap();
    let project = repository.list().unwrap().remove(0);
    let stored = repository.load(project.id).unwrap();
    assert!(stored.revision.0 >= confirmed);
    let edits = usize::try_from(stored.revision.0).unwrap();
    assert_eq!(stored.timeline.tracks().len(), edits);
    assert_eq!((stored.steps.len(), stored.cursor), (edits, edits));
}

fn edit_forever(path: &str) -> ! {
    let repository = SqliteRepository::open(path.as_ref()).unwrap();
    let project = Project {
        id: ProjectId::generate(),
        name: "Crash".into(),
    };
    let timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    repository.create(&project, &timeline).unwrap();
    let stored = repository.load(project.id).unwrap();
    let mut history = History::new(stored.timeline, stored.revision);
    println!();
    loop {
        let expected = history.revision();
        let command = EditCommand::AddTrack {
            id: TrackId::generate(),
            kind: TrackKind::Video,
            name: "V".into(),
            index: 0,
        };
        let (forward, backward) = history
            .apply(&[command], &AssetCatalog::new())
            .unwrap()
            .unwrap();
        let change = HistoryChange::Applied {
            forward: Box::new(forward),
            backward: Box::new(backward),
            origin: Origin::User,
        };
        repository
            .commit(
                project.id,
                expected,
                history.timeline(),
                history.cursor(),
                &change,
            )
            .unwrap();
        println!("confirmed {}", history.revision().0);
        std::io::stdout().flush().unwrap();
    }
}
