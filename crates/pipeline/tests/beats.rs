#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{Asset, AssetId, CancelFlag, MediaAnalyzer, MediaError, MediaProbe};
use media_io::Probe;
use pipeline::LocalAnalyzer;
use std::path::Path;
use tempfile::TempDir;

const RATE: u32 = 44_100;
const SECONDS: u32 = 20;

fn tapped(folder: &Path) -> Asset {
    let path = folder.join("taps.wav");
    let samples = (0..RATE * SECONDS).map(|index| {
        let since = index % (RATE / 2);
        let is_high = since % 44 < 22;
        match (since < RATE / 40, is_high) {
            (false, _) => 0_i16,
            (true, true) => 12_000,
            (true, false) => -12_000,
        }
    });
    let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let length = u32::try_from(data.len()).unwrap();
    let mut file = Vec::new();
    for part in [
        &b"RIFF"[..],
        &(36 + length).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &RATE.to_le_bytes(),
        &(RATE * 2).to_le_bytes(),
        &2_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &length.to_le_bytes(),
        &data,
    ] {
        file.extend_from_slice(part);
    }
    std::fs::write(&path, file).unwrap();
    Asset {
        id: AssetId::generate(),
        info: Probe.probe(&path).unwrap(),
        path,
        content_hash: "taps".into(),
    }
}

#[test]
fn the_beats_of_a_file_are_found_without_a_speech_model() {
    let folder = TempDir::new().unwrap();
    let asset = tapped(folder.path());
    let analyzer = LocalAnalyzer::new(None);
    let beats = analyzer.beats(&asset, &CancelFlag::default()).unwrap();
    let tempo = domain::tempo(&beats).unwrap();
    assert!((tempo - 120.0).abs() < 0.5, "{tempo}");
    for beat in &beats {
        let after = beat.as_millis() % 500;
        assert!(after.min(500 - after) <= 20, "{}", beat.as_millis());
    }
}

#[test]
fn a_cancelled_or_soundless_file_has_no_beats() {
    let folder = TempDir::new().unwrap();
    let mut asset = tapped(folder.path());
    let analyzer = LocalAnalyzer::new(None);
    let cancel = CancelFlag::default();
    cancel.cancel();
    let stopped = analyzer.beats(&asset, &cancel);
    assert!(matches!(stopped, Err(MediaError::Cancelled)));
    asset.info.has_audio = false;
    let silent = analyzer.beats(&asset, &CancelFlag::default());
    assert_eq!(silent.unwrap(), []);
}
