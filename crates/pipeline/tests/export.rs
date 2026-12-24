#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Asset, AssetCatalog, AssetId, CancelFlag, Canvas, Clip, ClipId, Content, EditCommand,
    ExportRequest, FrameRate, LinkId, MediaError, MediaProbe, Placement, SequenceId, Speed,
    TimeCode, Timeline, TrackId, TrackKind, VideoExporter, apply,
};
use media_io::{AudioFormat, Mp4Writer, Nv12, Probe, VideoFormat, VideoReader, read_audio};
use pipeline::GpuExporter;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const SOUND: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 1,
};

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn flashing_source(folder: &Path, seconds: usize) -> PathBuf {
    let path = folder.join("source.mp4");
    let format = VideoFormat {
        width: 640,
        height: 360,
        frame_rate: FrameRate::FPS_30,
    };
    let mut writer = Mp4Writer::create(&path, format).unwrap();
    let chroma = vec![128_u8; 640 * 180];
    for frame in 0..seconds * 30 {
        let on = frame % 30 < 3;
        writer
            .write_video(&Nv12 {
                luma: &vec![if on { 235 } else { 16 }; 640 * 360],
                chroma: &chroma,
                stride: 640,
            })
            .unwrap();
        let beep: Vec<[f32; 2]> = (0..1600)
            .map(|index| [if on && index % 48 < 24 { 0.5 } else { 0.0 }; 2])
            .collect();
        writer.write_audio(&beep).unwrap();
    }
    writer.finish().unwrap();
    path
}

fn request(source: &Path, output: PathBuf, cuts: &[(i64, i64)]) -> ExportRequest {
    let asset = Asset {
        id: AssetId::generate(),
        path: source.to_owned(),
        content_hash: "test".into(),
        info: Probe.probe(source).unwrap(),
    };
    let (picture, sound) = (TrackId::generate(), TrackId::generate());
    let add_track = |id, kind| EditCommand::AddTrack {
        id,
        kind,
        name: "track".into(),
        index: usize::MAX,
    };
    let mut commands = vec![
        add_track(picture, TrackKind::Video),
        add_track(sound, TrackKind::Audio),
    ];
    let mut at = TimeCode::ZERO;
    for (from, to) in cuts {
        let link = LinkId::generate();
        let clip = || {
            let mut clip = Clip::new(
                ClipId::generate(),
                at,
                ms(to - from),
                Content::Asset {
                    asset_id: asset.id,
                    source_start: ms(*from),
                    speed: Speed::NORMAL,
                },
            );
            clip.link = Some(link);
            clip
        };
        let mut clips = vec![(picture, clip())];
        if asset.info.has_audio {
            clips.push((sound, clip()));
        }
        commands.push(EditCommand::AddClips {
            clips,
            placement: Placement::Strict,
        });
        at += ms(to - from);
    }
    let base = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    ExportRequest {
        timeline: Arc::new(apply(&base, &commands, &catalog).unwrap()),
        assets: HashMap::from([(asset.id, asset)]),
        output,
    }
}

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
    GpuExporter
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
fn cancelling_is_quick_and_leaves_no_files() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 60);
    let output = folder.path().join("out.mp4");
    let request = request(&source, output, &[(0, 60_000)]);
    let cancel = CancelFlag::default();
    let stopped = std::thread::scope(|scope| {
        let export = scope.spawn(|| GpuExporter.export(&request, &cancel, &|_| {}));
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
        GpuExporter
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
