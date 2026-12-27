#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

#[expect(dead_code, reason = "only some of the shared helpers are measured")]
mod common;

use common::{ms, request, sized_source};
use domain::{
    AssetCatalog, CancelFlag, ColorStep, EditCommand, Effect, EffectKind, ExportRequest,
    LightCopies, PlaybackEngine, Tone, VideoExporter, apply,
};
use pipeline::{GpuExporter, Player};
use render::headless_gpu;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use video_surface::VideoSurface;

const PATIENCE: Duration = Duration::from_secs(20);

fn sequence(player: &Player) -> u64 {
    player.latest_frame().map_or(0, |frame| frame.sequence)
}

fn drawn_after(player: &Player, action: impl FnOnce()) -> Duration {
    let before = sequence(player);
    let started = Instant::now();
    action();
    while sequence(player) == before {
        assert!(started.elapsed() < PATIENCE, "nothing was drawn");
        sleep(Duration::from_micros(200));
    }
    started.elapsed()
}

fn worked(request: &ExportRequest) -> ExportRequest {
    let step = |index: u8| {
        let mut step = ColorStep {
            exposure: 0.1 * f32::from(index % 3),
            tone: Some(Tone::SKIN),
            ..ColorStep::default()
        };
        step.curves.light = vec![[0.5, 0.52]];
        step
    };
    let clip = request.timeline.tracks()[0].clips[0].id;
    let effects = [
        EffectKind::BackgroundFill,
        EffectKind::Glow,
        EffectKind::Grain,
    ];
    let commands = [
        EditCommand::SetColorSteps {
            clip,
            steps: (0..4).map(step).collect(),
        },
        EditCommand::SetEffects {
            clip,
            effects: effects.map(Effect::new).into(),
        },
    ];
    let assets = request.assets.values();
    let catalog: AssetCatalog = assets.map(|asset| (asset.id, asset.facts())).collect();
    ExportRequest {
        timeline: Arc::new(apply(&request.timeline, &commands, &catalog).unwrap()),
        ..request.clone()
    }
}

fn told(label: &str, mut taken: Vec<Duration>) {
    taken.sort();
    let last = taken.len() - 1;
    println!(
        "{label}: median {:?}, p95 {:?}, longest {:?}",
        taken[last / 2],
        taken[last * 95 / 100],
        taken[last]
    );
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn the_preview_answers_soon_to_opening_and_moving() {
    let folder = TempDir::new().unwrap();
    let source = sized_source(folder.path(), 40, (1920, 1080));
    let plain = request(&source, folder.path().join("unused.mp4"), &[(0, 39_000)]);
    for (name, request) in [("plain", plain.clone()), ("worked", worked(&plain))] {
        let player = Player::default();
        player.attach(headless_gpu().unwrap());
        let shown = Arc::clone(&request.timeline);
        let first = drawn_after(&player, || {
            player.show(shown, request.assets.clone(), LightCopies::new());
        });
        println!("{name}: first picture {first:?}");
        let seek = |label: &str, places: Vec<i64>| {
            let moved = places
                .into_iter()
                .map(|place| drawn_after(&player, || player.seek(ms(place))));
            told(&format!("{name}: {label}"), moved.collect());
        };
        seek(
            "jumping",
            (0..60).map(|index| index * 7919 % 38_000).collect(),
        );
        seek(
            "forward by frames",
            (0..100).map(|index| 5000 + index * 34).collect(),
        );
        seek(
            "backward by frames",
            (0..100).map(|index| 20_000 - index * 34).collect(),
        );
    }
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn a_video_with_color_steps_and_effects_is_exported_soon() {
    let folder = TempDir::new().unwrap();
    let source = sized_source(folder.path(), 20, (1920, 1080));
    let output = folder.path().join("out.mp4");
    let plain = request(&source, output, &[(0, 20_000)]);
    for (name, request) in [("plain", plain.clone()), ("worked", worked(&plain))] {
        for _ in 0..2 {
            let started = Instant::now();
            GpuExporter::default()
                .export(&request, &CancelFlag::default(), &|_| {})
                .unwrap();
            println!("{name}: 600 frames exported in {:?}", started.elapsed());
        }
    }
}
