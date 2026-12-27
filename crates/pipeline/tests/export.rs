#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

mod common;

use common::{flashing_source, ms, request};
use domain::{AssetCatalog, CancelFlag, EditCommand, MediaError, MediaProbe, VideoExporter, apply};
use media_io::{AudioFormat, Probe, VideoReader, read_audio};
use pipeline::GpuExporter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const SOUND: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 1,
};

fn flashes(path: &Path) -> Vec<i64> {
    let mut reader = VideoReader::open(path).unwrap();
    let mut found = Vec::new();
    let mut lit = false;
    while let Some(picture) = reader.next_picture().unwrap() {
        let middle = picture.height() as usize / 2 * picture.stride(0);
        let row = &picture.plane(0)[middle..middle + picture.width() as usize];
        let level =
            row.iter().map(|value| u64::from(*value)).sum::<u64>() / u64::from(picture.width());
        let bright = level > 150;
        if bright && !lit {
            found.push(picture.time.as_millis());
        }
        lit = bright;
    }
    found
}

fn beeps(path: &Path) -> Vec<i64> {
    let samples = read_audio(path, None, SOUND, &CancelFlag::default()).unwrap();
    let mut found = Vec::new();
    let mut quiet = 4800;
    for (index, value) in samples.iter().enumerate() {
        if value.abs() > 0.01 {
            if quiet >= 4800 {
                found.push(i64::try_from(index).unwrap() / 48);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    found
}

fn worst_offset(path: &Path) -> (usize, i64) {
    let (flashes, beeps) = (flashes(path), beeps(path));
    assert_eq!(flashes.len(), beeps.len(), "{flashes:?} {beeps:?}");
    let worst = flashes
        .iter()
        .zip(&beeps)
        .map(|(flash, beep)| (flash - beep).abs())
        .max();
    (flashes.len(), worst.unwrap())
}

#[test]
fn picture_and_sound_stay_together_across_cuts() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 12);
    let output = folder.path().join("out.mp4");
    let cuts = [(8500, 10_500), (1500, 3500), (5700, 7700)];
    GpuExporter::default()
        .export(
            &request(&source, output.clone(), &cuts),
            &CancelFlag::default(),
            &|_| {},
        )
        .unwrap();
    let (count, worst) = worst_offset(&output);
    assert_eq!(count, 6);
    assert!(worst <= 40, "worst offset {worst} ms");
    let info = Probe.probe(&output).unwrap();
    assert_eq!((info.width, info.height), (1080, 1920));
    assert!((info.duration.unwrap() - ms(6000)).as_millis().abs() <= 40);
}

#[test]
fn square_and_horizontal_videos_are_exported_in_their_size() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 2);
    for (width, height) in [(1080, 1080), (1920, 1080)] {
        let output = folder.path().join(format!("{width}x{height}.mp4"));
        let mut request = request(&source, output.clone(), &[(0, 1000)]);
        let canvas = request.timeline.canvas().with_size(width, height);
        let change = [EditCommand::SetCanvas { canvas }];
        let assets = request.assets.values();
        let catalog: AssetCatalog = assets.map(|asset| (asset.id, asset.facts())).collect();
        request.timeline = Arc::new(apply(&request.timeline, &change, &catalog).unwrap());
        GpuExporter::default()
            .export(&request, &CancelFlag::default(), &|_| {})
            .unwrap();
        let info = Probe.probe(&output).unwrap();
        assert_eq!((info.width, info.height), (width, height));
    }
}

#[test]
fn a_transparent_image_lets_the_background_through() {
    let folder = TempDir::new().unwrap();
    let media = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
    for name in ["half-transparent.png", "half-transparent.webp"] {
        let output = folder.path().join(format!("{name}.mp4"));
        let request = request(&media.join(name), output.clone(), &[(0, 500)]);
        GpuExporter::default()
            .export(&request, &CancelFlag::default(), &|_| {})
            .unwrap();
        let mut reader = VideoReader::open(&output).unwrap();
        let picture = reader.next_picture().unwrap().unwrap();
        let row = &picture.plane(0)[picture.stride(0) * 960..];
        assert!(row[200].abs_diff(235) <= 3, "white is {}", row[200]);
        assert!(row[900].abs_diff(16) <= 3, "transparent is {}", row[900]);
    }
}

#[test]
fn cancelling_is_quick_and_leaves_no_files() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 60);
    let output = folder.path().join("out.mp4");
    let request = request(&source, output, &[(0, 60_000)]);
    let cancel = CancelFlag::default();
    let stopped = std::thread::scope(|scope| {
        let export = scope.spawn(|| GpuExporter::default().export(&request, &cancel, &|_| {}));
        std::thread::sleep(Duration::from_millis(1500));
        let asked = Instant::now();
        assert!(
            !export.is_finished(),
            "the export ended before the test could cancel it"
        );
        cancel.cancel();
        assert!(matches!(export.join().unwrap(), Err(MediaError::Cancelled)));
        asked.elapsed()
    });
    assert!(stopped < Duration::from_secs(1), "took {stopped:?}");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
#[ignore = "needs the folder in VIDEO_EDITOR_TEST_MEDIA"]
fn phone_footage_is_exported() {
    let media = PathBuf::from(std::env::var("VIDEO_EDITOR_TEST_MEDIA").unwrap());
    let results = media.join("results");
    std::fs::create_dir_all(&results).unwrap();
    for name in ["rotated.mp4", "hdr_hlg.mp4", "vfr.mp4"] {
        let output = results.join(name);
        let request = request(&media.join(name), output.clone(), &[(500, 3500)]);
        GpuExporter::default()
            .export(&request, &CancelFlag::default(), &|_| {})
            .unwrap();
        let length = Probe.probe(&output).unwrap().duration.unwrap();
        assert!((length - ms(3000)).as_millis().abs() <= 40, "{name}");
        if name == "vfr.mp4" {
            let (count, worst) = worst_offset(&output);
            assert!(count >= 2 && worst <= 40, "{count} flashes, {worst} ms");
        }
    }
}
