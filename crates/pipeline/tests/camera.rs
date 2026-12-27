#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

#[expect(dead_code, reason = "each test file uses some of the helpers")]
mod common;

use common::{ms, request};
use domain::{
    Animated, CameraMeter, CameraMove, CancelFlag, Canvas, ClipId, Easing, EditCommand, Encoding,
    ExportRequest, FrameRate, Keyframe, MediaError, SequenceId, Steady, TimeCode, TimeRange,
    Transform, VideoExporter, apply,
};
use media_analysis::CameraTracker;
use media_io::{Mp4Writer, Nv12, VideoFormat, VideoReader};
use pipeline::{GpuExporter, LocalCamera};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tempfile::TempDir;

type Pose = [f32; 3];

fn speck(x: i32, y: i32) -> f32 {
    let mixed = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
    f32::from(u8::try_from((mixed >> 16) & 0xff).unwrap())
}

#[expect(clippy::cast_possible_truncation, reason = "a synthetic picture")]
fn scenery(x: f32, y: f32, grain: f32) -> f32 {
    let (x, y) = (x / grain, y / grain);
    let (left, top) = (x.floor(), y.floor());
    let ease = |part: f32| part * part * (3.0 - 2.0 * part);
    let (across, down) = (ease(x - left), ease(y - top));
    let (left, top) = (left as i32, top as i32);
    let above = speck(left, top) * (1.0 - across) + speck(left + 1, top) * across;
    let below = speck(left, top + 1) * (1.0 - across) + speck(left + 1, top + 1) * across;
    above * (1.0 - down) + below * down
}

fn shaken(frame: f32) -> Pose {
    let wave = |period: f32, phase: f32| (frame * std::f32::consts::TAU / period + phase).sin();
    [
        0.010 * wave(9.0, 0.3) + 0.007 * wave(14.0, 1.0),
        0.008 * wave(11.0, 0.0) + 0.004 * wave(5.0, 2.0),
        0.008 * wave(13.0, 0.7),
    ]
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a synthetic picture"
)]
fn filmed_at(
    frame_rate: FrameRate,
    folder: &Path,
    size: (usize, usize),
    frames: usize,
    pose: fn(f32) -> Pose,
) -> PathBuf {
    let (width, height) = size;
    let path = folder.join(format!("filmed-{width}.mp4"));
    let format = VideoFormat {
        width: u32::try_from(width).unwrap(),
        height: u32::try_from(height).unwrap(),
        frame_rate,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(&path, format).unwrap();
    let chroma = vec![128_u8; width * height / 2];
    let unit = width as f32;
    for frame in 0..frames {
        let [x, y, turn] = pose(frame as f32);
        let (sin, cos) = turn.sin_cos();
        let mut luma = Vec::with_capacity(width * height);
        for row in 0..height {
            for column in 0..width {
                let across = (column as f32 + 0.5) / unit - 0.5 - x;
                let down = (row as f32 + 0.5) / unit - 0.5 * height as f32 / unit - y;
                let from = [across * cos + down * sin, down * cos - across * sin];
                let value =
                    scenery(from[0], from[1], 0.05) * 0.6 + scenery(from[0], from[1], 0.013) * 0.4;
                luma.push((16.0 + value * 0.85) as u8);
            }
        }
        writer
            .write_video(&Nv12 {
                luma: &luma,
                chroma: &chroma,
                stride: width,
            })
            .unwrap();
    }
    writer.finish().unwrap();
    path
}

fn filmed(folder: &Path, size: (usize, usize), frames: usize, pose: fn(f32) -> Pose) -> PathBuf {
    filmed_at(FrameRate::FPS_30, folder, size, frames, pose)
}

fn moves(path: &Path) -> Vec<CameraMove> {
    let mut reader = VideoReader::open(path).unwrap();
    let mut tracker: Option<CameraTracker> = None;
    while let Some(picture) = reader.next_picture().unwrap() {
        let size = (picture.width() as usize, picture.height() as usize);
        tracker
            .get_or_insert_with(|| CameraTracker::new(size, 0))
            .push(picture.time, picture.plane(0), picture.stride(0));
    }
    let frames = tracker.unwrap().finish();
    frames[1..]
        .iter()
        .map(|frame| frame.moved.unwrap())
        .collect()
}

#[expect(clippy::cast_precision_loss, reason = "a few hundred frames")]
fn shake(moves: &[CameraMove]) -> f32 {
    let jumps = moves.windows(2).map(|pair| {
        let change = |part: fn(&CameraMove) -> f32| (part(&pair[1]) - part(&pair[0])).powi(2);
        change(|own| own.x) + change(|own| own.y) + change(|own| own.turn) / 4.0
    });
    (jumps.sum::<f32>() / moves.len() as f32).sqrt()
}

struct Shot {
    request: ExportRequest,
    clip: ClipId,
}

fn shot(source: &Path, length: i64, size: (u32, u32)) -> Shot {
    let mut request = request(source, PathBuf::new(), &[(0, length)]);
    let canvas = Canvas::VERTICAL.with_size(size.0, size.1);
    let clip = request.timeline.tracks()[0].clips[0].id;
    let commands = [EditCommand::SetCanvas { canvas }];
    request.timeline = Arc::new(edited(&request, &commands));
    Shot { request, clip }
}

fn edited(request: &ExportRequest, commands: &[EditCommand]) -> domain::Timeline {
    let catalog = request
        .assets
        .values()
        .map(|asset| (asset.id, asset.facts()))
        .collect();
    apply(&request.timeline, commands, &catalog).unwrap()
}

fn exported(shot: &Shot, folder: &Path, name: &str, commands: &[EditCommand]) -> PathBuf {
    let output = folder.join(name);
    let request = ExportRequest {
        timeline: Arc::new(edited(&shot.request, commands)),
        output: output.clone(),
        ..shot.request.clone()
    };
    GpuExporter::default()
        .export(&request, &CancelFlag::default(), &|_| {})
        .unwrap();
    output
}

fn steadying(shot: &Shot, length: i64) -> EditCommand {
    let asset = shot.request.assets.values().next().unwrap();
    let range = TimeRange::new(TimeCode::ZERO, ms(length)).unwrap();
    let path = LocalCamera
        .camera_path(asset, range, &CancelFlag::default(), &|_| {})
        .unwrap();
    EditCommand::Stabilise {
        clip: shot.clip,
        strength: Some(Steady::USUAL_STRENGTH),
        path: Some(Arc::new(path)),
    }
}

#[test]
fn a_shaky_video_is_exported_steady_and_the_same_inside_a_nested_clip() {
    let folder = TempDir::new().unwrap();
    let source = filmed(folder.path(), (640, 360), 90, shaken);
    let shot = shot(&source, 3000, (640, 360));
    let steady = steadying(&shot, 3000);
    let nest = EditCommand::Nest {
        clips: vec![shot.clip],
        sequence: SequenceId::generate(),
    };
    let before = shake(&moves(&exported(&shot, folder.path(), "raw.mp4", &[])));
    let after = exported(
        &shot,
        folder.path(),
        "steady.mp4",
        std::slice::from_ref(&steady),
    );
    let after = shake(&moves(&after));
    let nested = exported(&shot, folder.path(), "nested.mp4", &[steady, nest]);
    let nested = shake(&moves(&nested));
    println!("shake {before} -> {after}, nested {nested}");
    assert!(after < before * 0.12, "{after} of {before}");
    assert!((nested - after).abs() < before * 0.02, "{nested}");
}

#[test]
fn a_light_copy_with_fewer_frames_is_as_steady_as_the_original() {
    let folder = TempDir::new().unwrap();
    let quick = |frame: f32| shaken(frame / 2.0);
    let fast = FrameRate::new(60, 1).unwrap();
    let source = filmed_at(fast, folder.path(), (640, 360), 120, quick);
    let shot = shot(&source, 2000, (640, 360));
    let late = EditCommand::Trim {
        clip: shot.clip,
        edge: domain::Edge::Start,
        delta: TimeCode::from_ticks(domain::TICKS_PER_SECOND / 60),
        mode: domain::TrimMode::Ripple,
    };
    let steady = steadying(&shot, 2000);
    let light = exported(&shot, folder.path(), "light.mp4", &[]);
    let commands = [steady, late];
    let original = exported(&shot, folder.path(), "steady.mp4", &commands);
    let mut lighter = shot;
    for asset in lighter.request.assets.values_mut() {
        asset.path.clone_from(&light);
    }
    let copied = exported(&lighter, folder.path(), "copied.mp4", &commands);
    let [raw, original, copied] = [&light, &original, &copied].map(|path| shake(&moves(path)));
    println!("raw {raw}, original {original}, light copy {copied}");
    assert!(original < raw * 0.15 && copied < raw * 0.15);
}

#[test]
fn a_dark_painting_with_few_details_is_steadied_too() {
    let folder = TempDir::new().unwrap();
    let painting =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/girl-with-a-pearl-earring.jpg");
    let still = shot(&painting, 3000, (640, 360));
    let shaking = |part: usize| {
        let frames = (0..90_u8).map(|frame| Keyframe {
            at: TimeCode::from_ticks(domain::TICKS_PER_SECOND / 30 * i64::from(frame)),
            value: shaken(f32::from(frame))[part],
            easing: Easing::Hold,
        });
        Animated::Keyframes(frames.collect())
    };
    let transform = Transform {
        x: shaking(0),
        y: shaking(1),
        scale: Animated::Fixed(1.1),
        ..Transform::default()
    };
    let shake_it = EditCommand::SetTransform {
        clip: still.clip,
        transform,
    };
    let filmed = exported(&still, folder.path(), "filmed.mp4", &[shake_it]);
    let shot = shot(&filmed, 3000, (640, 360));
    let steady = steadying(&shot, 3000);
    let before = shake(&moves(&filmed));
    let after = shake(&moves(&exported(
        &shot,
        folder.path(),
        "steady.mp4",
        &[steady],
    )));
    println!("painting {before} -> {after}");
    assert!(after < before * 0.15, "{after} of {before}");
}

#[test]
fn an_intended_pan_goes_on_at_its_speed_and_a_stop_is_heard() {
    let folder = TempDir::new().unwrap();
    let source = filmed(folder.path(), (640, 360), 60, |frame| {
        let [x, y, turn] = shaken(frame);
        [x - 0.006 * frame, y, turn]
    });
    let shot = shot(&source, 2000, (640, 360));
    let steady = steadying(&shot, 2000);
    let moved = moves(&exported(&shot, folder.path(), "pan.mp4", &[steady]));
    #[expect(clippy::cast_precision_loss, reason = "a few frames")]
    let speed = moved.iter().map(|own| own.x).sum::<f32>() / moved.len() as f32;
    assert!((-0.0085..-0.0055).contains(&speed), "{speed}");
    assert!(moved.iter().all(|own| own.x < -0.003), "{moved:?}");

    let asset = shot.request.assets.values().next().unwrap();
    let cancel = CancelFlag::default();
    cancel.cancel();
    let range = TimeRange::new(TimeCode::ZERO, ms(2000)).unwrap();
    let stopped = LocalCamera.camera_path(asset, range, &cancel, &|_| {});
    assert!(matches!(stopped, Err(MediaError::Cancelled)));
}

#[test]
#[ignore = "measures the speed with a minute of full HD"]
fn a_minute_of_full_hd_is_measured_quickly() {
    let folder = TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let source = filmed(folder.path(), (1920, 1080), 1800, shaken);
    let shot = shot(&source, 60_000, (1920, 1080));
    let started = Instant::now();
    let steady = steadying(&shot, 60_000);
    println!("measured in {:?}", started.elapsed());
    let started = Instant::now();
    let timeline = edited(&shot.request, &[steady]);
    println!("smoothed in {:?}", started.elapsed());
    let clip = timeline.clip(shot.clip).unwrap().1.clone();
    let started = Instant::now();
    for frame in 0..1800 {
        std::hint::black_box(timeline.steadied(&clip, ms(frame * 33)));
    }
    println!("one frame in {:?}", started.elapsed() / 1800);
}
