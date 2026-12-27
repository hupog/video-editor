#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{OwnFiles, UNFINISHED_PREFIX, UNFINISHED_SUFFIX};
use std::fs::{File, create_dir_all, write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use storage::DataFolder;
use tempfile::TempDir;

const PROJECT: &str = "0190b2d4-5c1e-7a33-8f00-aaaaaaaaaaaa";

fn copy_name(letter: &str) -> String {
    format!("{}.mp4", letter.repeat(64))
}

fn put(path: &Path, content: &[u8]) -> PathBuf {
    create_dir_all(path.parent().unwrap()).unwrap();
    write(path, content).unwrap();
    path.to_owned()
}

fn age(path: &Path) {
    let past = SystemTime::now() - Duration::from_hours(1);
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(past).unwrap();
}

#[test]
fn only_exact_light_copies_are_listed_and_removed() {
    let root = TempDir::new().unwrap();
    let copies = root.path().join("light-copies");
    let own = put(&copies.join(copy_name("a")), b"12345");
    let strange = [
        "boda.mp4".to_owned(),
        copy_name("E"),
        copy_name("g"),
        format!("{}.mov", "a".repeat(64)),
        format!("{}.mp4", "a".repeat(63)),
        format!("{}.mp4.partial", "a".repeat(64)),
        format!("nested/{}", copy_name("b")),
    ];
    let strange: Vec<_> = strange
        .iter()
        .map(|name| put(&copies.join(name), b"mine"))
        .collect();
    create_dir_all(copies.join(copy_name("c"))).unwrap();
    let outside = put(&root.path().join(copy_name("d")), b"mine");
    let folder = DataFolder::open(root.path());
    let listed: Vec<_> = folder.light_copies();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].path.as_path(), listed[0].bytes),
        (own.as_path(), 5)
    );
    for name in [
        "boda.mp4",
        &format!("../{}", copy_name("d")),
        &format!("nested/{}", copy_name("b")),
        &copy_name("c"),
        &outside.to_string_lossy(),
    ] {
        assert!(!folder.remove_light_copy(name), "{name}");
    }
    assert!(folder.remove_light_copy(&listed[0].name));
    assert!(!own.exists() && outside.is_file());
    assert!(strange.iter().all(|path| path.is_file()));
}

#[cfg(unix)]
#[test]
fn links_are_never_followed_nor_removed() {
    use std::os::unix::fs::symlink;
    let elsewhere = TempDir::new().unwrap();
    let precious = put(&elsewhere.path().join(copy_name("a")), b"precious");
    let root = TempDir::new().unwrap();
    symlink(elsewhere.path(), root.path().join("light-copies")).unwrap();
    symlink(elsewhere.path(), root.path().join("web-media")).unwrap();
    let folder = DataFolder::open(root.path());
    assert_eq!(folder.light_copies().len(), 0);
    assert!(!folder.remove_light_copy(&copy_name("a")));
    assert_eq!(folder.space().light_copies, 0);

    let root = TempDir::new().unwrap();
    let copies = root.path().join("light-copies");
    create_dir_all(&copies).unwrap();
    symlink(&precious, copies.join(copy_name("a"))).unwrap();
    let folder = DataFolder::open(root.path());
    folder.mark_light_copy_used(&copy_name("a"));
    assert_eq!(folder.light_copies().len(), 0);
    assert!(!folder.remove_light_copy(&copy_name("a")));
    assert!(copies.join(copy_name("a")).is_symlink());
    assert!(precious.is_file());
}

#[test]
fn web_media_is_removed_only_by_its_exact_place() {
    let root = TempDir::new().unwrap();
    let web = root.path().join("web-media");
    let own = put(
        &web.join(PROJECT).join("Olas-del-mar-0a1b2c3d.webm"),
        b"123",
    );
    put(&web.join(PROJECT).join("notes.txt"), b"mine");
    put(&web.join("other").join("Olas-0a1b2c3d.webm"), b"mine");
    let folder = DataFolder::open(root.path());
    let listed = folder.web_media();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, own);
    assert!(!folder.remove_web_media(&format!("{PROJECT}/notes.txt")));
    assert!(!folder.remove_web_media("other/Olas-0a1b2c3d.webm"));
    assert!(!folder.remove_web_media(&format!(
        "{PROJECT}/../{PROJECT}/Olas-del-mar-0a1b2c3d.webm"
    )));
    assert!(folder.remove_web_media(&listed[0].name));
    assert!(!own.exists());
}

#[test]
fn abandoned_unfinished_files_are_cleaned_at_start() {
    let root = TempDir::new().unwrap();
    let unfinished = format!("{UNFINISHED_PREFIX}a1B2c3{UNFINISHED_SUFFIX}");
    let copies = root.path().join("light-copies");
    let web = root.path().join("web-media").join(PROJECT);
    let old = [
        put(&copies.join(copy_name("a") + ".partial"), b"1"),
        put(&web.join(&unfinished), b"1"),
        put(&root.path().join("models").join(&unfinished), b"1"),
    ];
    let kept = [
        put(&copies.join("boda.mp4.partial"), b"1"),
        put(&web.join(".tmpA1b2C3"), b"1"),
        put(&root.path().join(&unfinished), b"1"),
        put(&copies.join(copy_name("b")), b"1"),
    ];
    old.iter().chain(&kept).for_each(|path| age(path));
    let recent = put(&copies.join(copy_name("c") + ".partial"), b"1");
    drop(DataFolder::open(root.path()));
    assert!(old.iter().all(|path| !path.exists()));
    assert!(kept.iter().all(|path| path.exists()));
    assert!(recent.exists());
}

#[test]
fn nothing_is_cleaned_while_another_window_is_open() {
    let root = TempDir::new().unwrap();
    let first = DataFolder::open(root.path());
    let unfinished = put(
        &root
            .path()
            .join("light-copies")
            .join(copy_name("a") + ".partial"),
        b"1",
    );
    age(&unfinished);
    let second = DataFolder::open(root.path());
    assert!(unfinished.exists());
    assert!(!first.when_alone(&mut || panic!("another window is open")));
    drop(second);
    let mut done = false;
    assert!(first.when_alone(&mut || done = true));
    assert!(done);
    drop(first);
    drop(DataFolder::open(root.path()));
    assert!(!unfinished.exists());
}

#[test]
fn sizes_are_counted_by_kind() {
    let root = TempDir::new().unwrap();
    put(&root.path().join("projects.sqlite"), b"1234");
    put(&root.path().join("holiday.jpg"), b"not counted");
    put(&root.path().join("models/voice.bin"), b"123");
    put(&root.path().join("logs/editor.log"), b"12");
    let space = DataFolder::open(root.path()).space();
    assert_eq!((space.projects, space.speech_models, space.logs), (4, 3, 2));
}
