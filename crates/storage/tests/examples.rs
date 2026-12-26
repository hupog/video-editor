use domain::{
    Brief, DraftRecord, EditorialProfile, Example, ExampleId, ExampleRepository, Fingerprint,
    Project, ProjectId, ProjectRepository, Revision, SettingsRepository, StorageError, TimeCode,
    TimeRange,
};
use rusqlite::Connection;
use storage::SqliteRepository;

fn example(name: &str) -> Example {
    let cuts = [TimeCode::from_millis(1500)];
    Example {
        id: ExampleId::generate(),
        name: name.into(),
        project: None,
        brief: "Un anuncio".into(),
        profile: EditorialProfile::default(),
        spoken: "Hola a todos".into(),
        fingerprint: Fingerprint::of_video(TimeCode::from_millis(9000), &cuts, None),
        rating: None,
    }
}

#[test]
fn examples_survive_a_restart_and_can_be_replaced_and_forgotten() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("projects.sqlite");
    let first = SqliteRepository::open(&path).unwrap();
    let mut kept = example("one");
    let gone = example("two");
    first.save_example(&kept).unwrap();
    first.save_example(&gone).unwrap();
    kept.name = "renamed".into();
    first.save_example(&kept).unwrap();
    first.forget_example(gone.id).unwrap();
    assert!(matches!(
        first.forget_example(gone.id),
        Err(StorageError::NotFound)
    ));
    drop(first);
    let second = SqliteRepository::open(&path).unwrap();
    assert_eq!(second.examples().unwrap(), [kept]);
}

#[test]
fn a_database_from_before_the_examples_keeps_its_data_and_asks_for_consent() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("projects.sqlite");
    let old = Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../src/schema.sql"))
        .unwrap();
    old.execute_batch(
        r#"INSERT INTO setting (name, value)
           VALUES ('cloud_consent', '{"schema_version":1,"data":true}');
           INSERT INTO project (id, name, timeline)
           VALUES ('00000000-0000-0000-0000-000000000001', 'Demo', '');
           PRAGMA user_version = 1;"#,
    )
    .unwrap();
    drop(old);
    for round in 0..2 {
        let opened = SqliteRepository::open(&path).unwrap();
        assert_eq!(opened.list().unwrap()[0].name, "Demo");
        assert_eq!(opened.cloud_consent().unwrap(), round > 0);
        assert_eq!(opened.examples().unwrap().len(), round);
        opened.save_example(&example("new")).unwrap();
        opened.set_cloud_consent(true).unwrap();
    }
}

#[test]
fn the_last_request_of_a_project_is_remembered() {
    let repository = SqliteRepository::in_memory().unwrap();
    let project = Project {
        id: ProjectId::generate(),
        name: "Demo".into(),
    };
    let timeline =
        domain::Timeline::new(domain::SequenceId::generate(), domain::Canvas::VERTICAL).unwrap();
    repository.create(&project, &timeline).unwrap();
    assert_eq!(repository.last_brief(project.id).unwrap(), None);
    let ask = |text: &str| DraftRecord {
        brief: Brief {
            text: text.into(),
            duration: TimeRange::new(TimeCode::ZERO, TimeCode::from_millis(9000)).unwrap(),
        },
        model: "model".into(),
        revision: Revision(1),
        input_tokens: 0,
        output_tokens: 0,
        latency_ms: 0,
    };
    repository.record_draft(project.id, &ask("one")).unwrap();
    repository.record_draft(project.id, &ask("two")).unwrap();
    let last = repository.last_brief(project.id).unwrap().unwrap();
    assert_eq!(last.text, "two");
}

#[test]
fn nothing_of_a_forgotten_example_stays_in_the_files() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("projects.sqlite");
    let repository = SqliteRepository::open(&path).unwrap();
    let mut gone = example("one");
    gone.spoken = "palabras que nadie debe leer ".repeat(1000);
    repository.save_example(&gone).unwrap();
    repository.forget_example(gone.id).unwrap();
    for file in std::fs::read_dir(folder.path()).unwrap() {
        let file = file.unwrap().path();
        let content = std::fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&content);
        assert!(!text.contains("nadie debe leer"), "{}", file.display());
    }
}
