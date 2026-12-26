use crate::Preview;
use crate::exporter::common::{ms, request};
use crate::painter::{Painter, Side, Viewed};
use domain::{
    Asset, AssetCatalog, AssetId, Clip, ClipId, ColorMeasure, ColorStep, EditCommand,
    ExportRequest, MediaPreview, MediaProbe, Placement, TimeCode, Timeline, Tone, apply,
};
use media_io::Probe;
use render::headless_gpu;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const SIZE: (u32, u32) = (1080, 1920);
const SIDE: usize = 128;

fn picture(folder: &Path, name: &str, color: impl Fn(u8, u8) -> [u8; 3]) -> PathBuf {
    let side = 128_u8;
    let mut file = b"BM".to_vec();
    let pixels = u32::from(side) * u32::from(side) * 3;
    for value in [54 + pixels, 0, 54, 40, side.into(), side.into()] {
        file.extend(value.to_le_bytes());
    }
    file.extend([1, 0, 24, 0]);
    file.extend([0; 24]);
    for row in (0..side).rev() {
        for column in 0..side {
            let [red, green, blue] = color(column, row);
            file.extend([blue, green, red]);
        }
    }
    let path = folder.join(name);
    std::fs::write(&path, file).unwrap();
    path
}

fn changed(request: &ExportRequest, steps: Vec<ColorStep>) -> Timeline {
    let clip = request.timeline.tracks()[0].clips[0].id;
    let command = EditCommand::SetColorSteps { clip, steps };
    apply(&request.timeline, &[command], &catalog(request)).unwrap()
}

fn catalog(request: &ExportRequest) -> AssetCatalog {
    let assets = request.assets.values();
    assets.map(|asset| (asset.id, asset.facts())).collect()
}

fn at(sample: &[u8], x: usize, y: usize) -> [u8; 3] {
    let start = (y * SIDE + x) * 4;
    [sample[start], sample[start + 1], sample[start + 2]]
}

#[test]
fn the_two_halves_of_a_comparison_and_the_chosen_tone_are_only_seen_in_the_preview() {
    let folder = TempDir::new().unwrap();
    let source = picture(folder.path(), "red.bmp", |_, _| [200, 60, 50]);
    let request = request(&source, PathBuf::new(), &[(0, 1000)]);
    let mut step = ColorStep {
        saturation: 0.0,
        ..ColorStep::default()
    };
    let id = step.id;
    let gray = changed(&request, vec![step.clone()]);
    let gpu = headless_gpu().unwrap();
    let mut painter = Painter::new(gpu.clone(), SIZE, Path::new(""));
    let mut show = |timeline: &Timeline, viewed: &Viewed| {
        painter
            .compose(timeline, &request.assets, ms(100), viewed)
            .unwrap();
        let sample = painter.sample().unwrap();
        [30, 100].map(|x| at(&sample, x, 64))
    };
    let is_gray = |[red, _, blue]: [u8; 3]| red.abs_diff(blue) < 6;
    let mut other = Painter::new(gpu, SIZE, Path::new(""));
    other
        .compose(
            &request.timeline,
            &request.assets,
            ms(0),
            &Viewed::default(),
        )
        .unwrap();
    for side in [
        Side::WithoutColor(Arc::new(gray.without_color())),
        Side::Still(other.surface(0).view),
    ] {
        let viewed = Viewed {
            side: Some((side, 0.5)),
            revealed: None,
        };
        let [left, right] = show(&gray, &viewed);
        assert!(!is_gray(left) && is_gray(right), "{left:?} {right:?}");
    }
    step.saturation = 1.0;
    step.tone = Some(Tone::SKY);
    let picked = changed(&request, vec![step]);
    let viewed = Viewed {
        side: None,
        revealed: Some(id),
    };
    let [left, _] = show(&picked, &viewed);
    assert!(is_gray(left), "{left:?}");
    let [left, _] = show(&picked, &Viewed::default());
    assert!(!is_gray(left));
}

#[test]
fn a_clip_takes_the_color_of_another_one() {
    let folder = TempDir::new().unwrap();
    let own = picture(folder.path(), "own.bmp", |x, y| {
        [x / 2 + 20, x + y / 4, y / 2 + 60]
    });
    let other = picture(folder.path(), "other.bmp", |x, y| {
        [x + 90, x / 2 + y / 2 + 70, y / 2 + 20]
    });
    let mut request = request(&own, PathBuf::new(), &[(0, 1000)]);
    let asset = Asset {
        id: AssetId::generate(),
        path: other.clone(),
        content_hash: "other".into(),
        info: Probe.probe(&other).unwrap(),
    };
    let (track, first) = (
        request.timeline.tracks()[0].id,
        request.timeline.tracks()[0].clips[0].clone(),
    );
    let content = domain::Content::Asset {
        asset_id: asset.id,
        source_start: TimeCode::ZERO,
        speed: domain::Speed::NORMAL,
    };
    let second = Clip::new(ClipId::generate(), ms(1000), ms(1000), content);
    let wanted = second.id;
    request.assets.insert(asset.id, asset);
    let add = EditCommand::AddClips {
        clips: vec![(track, second)],
        placement: Placement::Strict,
    };
    let timeline = apply(&request.timeline, &[add], &catalog(&request)).unwrap();
    let measure = |timeline: &Timeline, clip: ClipId, at: i64| {
        let seen = timeline.measured(clip, |_| true);
        let frame = Preview::default()
            .frame(&seen, &request.assets, ms(at))
            .unwrap();
        ColorMeasure::of(&[frame])
    };
    let (before, goal) = (
        measure(&timeline, first.id, 500),
        measure(&timeline, wanted, 1500),
    );
    let step = before.matching(&goal);
    let command = EditCommand::SetColorSteps {
        clip: first.id,
        steps: vec![step],
    };
    let matched = apply(&timeline, &[command], &catalog(&request)).unwrap();
    let after = measure(&matched, first.id, 500);
    let far = |own: &ColorMeasure| own.distance(&goal);
    assert!(far(&before) > 0.08, "{}", far(&before));
    assert!(far(&after) < 0.02, "{}", far(&after));
}
