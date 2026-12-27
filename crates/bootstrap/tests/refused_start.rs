#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use bootstrap::{Config, start};
use domain::SettingsFacts;
use std::path::Path;
use tempfile::TempDir;

const VERSION_IN_THE_HEADER: std::ops::Range<usize> = 60..64;

fn config(data: &Path) -> Config {
    Config {
        data_dir: data.to_owned(),
        speech_model: None,
        ollama_url: "http://localhost:1".into(),
        light_copies_limit: 0,
        facts: SettingsFacts::default(),
    }
}

fn refused(data: &Path) -> [&'static str; 2] {
    start(&config(data)).err().unwrap().explained()
}

#[test]
fn projects_that_cannot_be_opened_are_explained_and_left_as_they_were() {
    let folder = TempDir::new().unwrap();
    let database = folder.path().join("projects.sqlite");
    drop(start(&config(folder.path())).unwrap());
    let mut newer = std::fs::read(&database).unwrap();
    newer[VERSION_IN_THE_HEADER].copy_from_slice(&99_u32.to_be_bytes());
    std::fs::write(&database, newer).unwrap();
    let [spanish, english] = refused(folder.path());
    assert!(spanish.contains("versión más nueva") && english.contains("newer version"));

    std::fs::write(&database, "not a database at all ".repeat(100)).unwrap();
    let before = std::fs::read(&database).unwrap();
    let [spanish, english] = refused(folder.path());
    assert!(spanish.contains("dañado") && english.contains("damaged"));
    assert_eq!(std::fs::read(&database).unwrap(), before);

    let blocked = folder.path().join("file");
    std::fs::write(&blocked, b"").unwrap();
    assert!(refused(&blocked.join("data"))[0].contains("carpeta"));
}
