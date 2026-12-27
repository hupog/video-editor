#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

#[expect(dead_code, reason = "each test file uses some of the helpers")]
mod common;

use common::flashing_source;
use domain::{Asset, AssetId, CancelFlag, FaceFinder, MediaProbe, TimeCode};
use media_io::Probe;
use pipeline::LocalFaces;
use std::path::Path;
use tempfile::TempDir;

fn asset(path: &Path) -> Asset {
    Asset {
        id: AssetId::generate(),
        path: path.to_owned(),
        content_hash: "test".into(),
        info: Probe.probe(path).unwrap(),
    }
}

#[test]
fn a_painted_face_is_found_where_it_is_and_an_empty_video_has_none() {
    let painting =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/girl-with-a-pearl-earring.jpg");
    let finder = LocalFaces::default();
    let cancel = CancelFlag::default();
    let found = finder
        .faces(&asset(&painting), &[TimeCode::ZERO], &cancel)
        .unwrap();
    assert_eq!(found[0].len(), 1, "{found:?}");
    let face = found[0][0];
    assert!((face.x - 0.45).abs() < 0.03 && (face.y - 0.44).abs() < 0.03);

    let folder = TempDir::new().unwrap();
    let flashes = flashing_source(folder.path(), 1);
    let times = [TimeCode::ZERO, TimeCode::from_millis(500)];
    let none = finder.faces(&asset(&flashes), &times, &cancel).unwrap();
    assert!(none.iter().all(Vec::is_empty) && none.len() == 2);
}
