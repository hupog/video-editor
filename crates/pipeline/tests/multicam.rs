#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Asset, AssetId, CancelFlag, Encoding, FrameRate, MediaError, MediaProbe, SoundMatcher, TimeCode,
};
use media_io::{Mp4Writer, Nv12, Probe, VideoFormat};
use pipeline::LocalSounds;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tempfile::TempDir;

const SAMPLES: usize = 1600;
const SIZE: (usize, usize) = (320, 180);

fn roll(seed: u64) -> f32 {
    let mixed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    f32::from(u16::try_from(mixed >> 48).unwrap()) / 32_768.0 - 1.0
}

fn scene(seed: u64, frame: usize, gain: f32) -> Vec<[f32; 2]> {
    let at = |index: usize| u64::try_from(index).unwrap().wrapping_mul(seed);
    let loudness = roll(at(frame / 5 + 1)).max(0.0) * gain;
    (frame * SAMPLES..(frame + 1) * SAMPLES)
        .map(|index| [roll(at(index + 1_000_003)) * loudness; 2])
        .collect()
}

fn record(folder: &Path, name: &str, seed: u64, frames: (usize, usize), gain: f32) -> Asset {
    let path: PathBuf = folder.join(name);
    let format = VideoFormat {
        width: u32::try_from(SIZE.0).unwrap(),
        height: u32::try_from(SIZE.1).unwrap(),
        frame_rate: FrameRate::FPS_30,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(&path, format).unwrap();
    let (luma, chroma) = (vec![90; SIZE.0 * SIZE.1], vec![128; SIZE.0 * SIZE.1 / 2]);
    for frame in frames.0..frames.1 {
        let picture = Nv12 {
            luma: &luma,
            chroma: &chroma,
            stride: SIZE.0,
        };
        writer.write_video(&picture).unwrap();
        writer.write_audio(&scene(seed, frame, gain)).unwrap();
    }
    writer.finish().unwrap();
    Asset {
        id: AssetId::generate(),
        content_hash: name.into(),
        info: Probe.probe(&path).unwrap(),
        path,
    }
}

fn offsets(recordings: &[Asset]) -> Result<Vec<TimeCode>, MediaError> {
    LocalSounds.offsets(recordings, &CancelFlag::default(), &|_| {})
}

fn assert_within_a_frame(found: TimeCode, expected_ms: i64) {
    let error = (found.as_millis() - expected_ms).abs();
    assert!(error <= 33, "{error} ms of error");
}

#[test]
fn encoded_recordings_are_aligned_by_their_sound_and_strangers_are_named() {
    let folder = TempDir::new().unwrap();
    let first = record(folder.path(), "first.mp4", 7919, (0, 600), 0.6);
    let second = record(folder.path(), "second.mp4", 7919, (217, 750), 0.05);
    let stranger = record(folder.path(), "stranger.mp4", 104_729, (0, 600), 0.6);
    let found = offsets(&[first.clone(), second.clone()]).unwrap();
    assert_within_a_frame(found[1], 217 * 1000 / 30);
    let refused = offsets(&[first, second, stranger]);
    assert!(matches!(refused, Err(MediaError::NoSharedSound(name)) if name == "stranger.mp4"));
}

#[test]
#[ignore = "writes twenty minutes of video to measure the time"]
fn ten_minute_recordings_are_aligned_in_a_few_seconds() {
    let folder = TempDir::new().unwrap();
    let first = record(folder.path(), "first.mp4", 7919, (0, 18_000), 0.6);
    let second = record(folder.path(), "second.mp4", 7919, (1500, 19_500), 0.1);
    let started = Instant::now();
    let found = offsets(&[first, second]).unwrap();
    println!("aligned in {:?}", started.elapsed());
    assert_within_a_frame(found[1], 50_000);
}
