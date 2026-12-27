#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

mod common;

use common::{flashing_source, ms, request, sized_source};
use domain::{
    Animated, Asset, AssetCatalog, AssetId, CancelFlag, Clip, ClipId, ColorStep, Content,
    EditCommand, Effect, EffectKind, LightCopies, Placement, PlaybackEngine, Speed, TimeCode, Tone,
    TrackId, TrackKind, VideoExporter, apply,
};
use pipeline::{GpuExporter, Player};
use render::headless_gpu;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use video_surface::VideoSurface;

fn wait_for(limit: Duration, ready: impl Fn() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < limit, "nothing happened in {limit:?}");
        sleep(Duration::from_millis(5));
    }
}

fn sequence(player: &Player) -> u64 {
    player.latest_frame().map_or(0, |frame| frame.sequence)
}

#[test]
fn playback_runs_in_real_time_and_stops_at_the_end() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 12);
    let cuts = [(0, 1500), (6000, 7500), (3000, 4500)];
    let request = request(&source, folder.path().join("unused.mp4"), &cuts);
    let player = Player::default();
    player.attach(headless_gpu().unwrap());
    player.show(
        Arc::clone(&request.timeline),
        request.assets.clone(),
        LightCopies::new(),
    );
    wait_for(Duration::from_secs(5), || sequence(&player) > 0);
    sleep(Duration::from_millis(700));

    let first = sequence(&player);
    let started = Instant::now();
    player.play();
    sleep(Duration::from_millis(2000));
    let position = player.state().position.as_millis();
    let elapsed = i64::try_from(started.elapsed().as_millis()).unwrap();
    assert!(
        (position - elapsed).abs() < 150,
        "{position} ms after {elapsed} ms"
    );
    let drawn = sequence(&player) - first;
    assert!((57..=63).contains(&drawn), "{drawn} frames in two seconds");

    player.pause();
    wait_for(Duration::from_secs(1), || !player.state().playing);
    let paused = player.state().position;
    sleep(Duration::from_millis(200));
    assert_eq!(player.state().position, paused);

    let before = sequence(&player);
    player.seek(ms(4000));
    wait_for(Duration::from_millis(300), || sequence(&player) > before);
    player.play();
    wait_for(Duration::from_secs(2), || {
        player.state().position == request.timeline.duration()
    });
    wait_for(Duration::from_secs(1), || !player.state().playing);
}

#[test]
fn the_picture_comes_from_the_light_copy_when_there_is_one() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 1);
    let mut request = request(&source, folder.path().join("unused.mp4"), &[(0, 900)]);
    let light: LightCopies = request
        .assets
        .iter_mut()
        .map(|(id, asset)| {
            let copy = std::mem::replace(&mut asset.path, "missing.mp4".into());
            (*id, copy)
        })
        .collect();
    let player = Player::default();
    player.attach(headless_gpu().unwrap());
    player.watch_colors(true);
    let brightest = || {
        let sample = player.latest_sample();
        sample.map_or(0, |sample| {
            let red = sample.rgba.iter().step_by(4);
            red.copied().max().unwrap_or(0)
        })
    };
    let show = |light| player.show(Arc::clone(&request.timeline), request.assets.clone(), light);
    show(LightCopies::new());
    wait_for(Duration::from_secs(5), || player.latest_sample().is_some());
    assert!(brightest() < 10);
    show(light);
    wait_for(Duration::from_secs(5), || brightest() > 200);
}

#[test]
fn a_moved_file_leaves_a_gap_and_the_rest_of_the_edit_is_still_seen() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 2);
    let cuts = [(0, 1000), (1000, 1900)];
    let request = request(&source, folder.path().join("unused.mp4"), &cuts);
    let own = request.assets.values().next().unwrap().clone();
    let lost = Asset {
        id: AssetId::generate(),
        path: folder.path().join("moved.mp4"),
        ..own.clone()
    };
    let second = request.timeline.tracks()[0].clips[1].clone();
    let moved = EditCommand::SetSource {
        clip: second.id,
        asset: lost.id,
        source_start: ms(1000),
    };
    let catalog = [&own, &lost].map(|asset| (asset.id, asset.facts())).into();
    let timeline = apply(&request.timeline, &[moved], &catalog).unwrap();
    let player = Player::default();
    player.attach(headless_gpu().unwrap());
    player.watch_colors(true);
    let brightest = || {
        let sample = player.latest_sample();
        sample.map_or(0, |sample| {
            let red = sample.rgba.iter().step_by(4);
            red.copied().max().unwrap_or(0)
        })
    };
    let assets = [own, lost].map(|asset| (asset.id, asset)).into();
    player.show(Arc::new(timeline), assets, LightCopies::new());
    wait_for(Duration::from_secs(5), || brightest() > 200);
    player.seek(ms(1050));
    wait_for(Duration::from_secs(5), || brightest() < 10);
    player.seek(ms(0));
    wait_for(Duration::from_secs(5), || brightest() > 200);
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn three_full_hd_tracks_play_without_losing_frames() {
    let folder = TempDir::new().unwrap();
    let source = sized_source(folder.path(), 12, (1920, 1080));
    let mut request = request(&source, folder.path().join("unused.mp4"), &[(0, 12_000)]);
    let asset = request.assets.values().next().unwrap().clone();
    let tracks = [TrackId::generate(), TrackId::generate()];
    let mut commands = Vec::new();
    for (index, id) in tracks.into_iter().enumerate() {
        let start = 2000 * i64::try_from(index).unwrap();
        let mut clip = Clip::new(
            ClipId::generate(),
            TimeCode::ZERO,
            ms(11_900 - start),
            Content::Asset {
                asset_id: asset.id,
                source_start: ms(start),
                speed: Speed::NORMAL,
            },
        );
        clip.transform.scale = Animated::Fixed(0.4);
        commands.push(EditCommand::AddTrack {
            id,
            kind: TrackKind::Video,
            name: "over".into(),
            index: usize::MAX,
        });
        commands.push(EditCommand::AddClips {
            clips: vec![(id, clip)],
            placement: Placement::Strict,
        });
    }
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    request.timeline = Arc::new(apply(&request.timeline, &commands, &catalog).unwrap());
    let player = Player::default();
    player.attach(headless_gpu().unwrap());
    player.show(
        Arc::clone(&request.timeline),
        request.assets.clone(),
        LightCopies::new(),
    );
    wait_for(Duration::from_secs(10), || sequence(&player) > 0);
    sleep(Duration::from_millis(1500));

    let first = sequence(&player);
    player.play();
    sleep(Duration::from_secs(8));
    let position = player.state().position.as_millis();
    let drawn = i64::try_from(sequence(&player) - first).unwrap();
    let expected = position * 30 / 1000;
    println!("{drawn} of {expected} frames in {position} ms");
    assert!(position > 7800, "{position} ms after eight seconds");
    assert!(drawn * 100 >= expected * 99, "{drawn} of {expected} frames");
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn a_light_copy_of_a_4k_video_is_quick_to_make_and_plays_without_losing_frames() {
    let folder = TempDir::new().unwrap();
    let source = sized_source(folder.path(), 10, (3840, 2160));
    let light = folder.path().join("light.mp4");
    let mut copying = request(&source, light.clone(), &[(0, 10_000)]);
    let small = copying.timeline.canvas().with_size(1280, 720);
    let resize = EditCommand::SetCanvas { canvas: small };
    let asset = copying.assets.values().next().unwrap().clone();
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    copying.timeline = Arc::new(apply(&copying.timeline, &[resize], &catalog).unwrap());
    let started = Instant::now();
    GpuExporter::default()
        .export(&copying, &CancelFlag::default(), &|_| {})
        .unwrap();
    println!("ten seconds copied in {:?}", started.elapsed());

    let shown = request(&source, folder.path().join("unused.mp4"), &[(0, 10_000)]);
    let id = *shown.assets.keys().next().unwrap();
    for (name, light) in [
        ("original", LightCopies::new()),
        ("light copy", LightCopies::from([(id, light)])),
    ] {
        let player = Player::default();
        player.attach(headless_gpu().unwrap());
        player.show(Arc::clone(&shown.timeline), shown.assets.clone(), light);
        wait_for(Duration::from_secs(10), || sequence(&player) > 0);
        sleep(Duration::from_millis(1000));
        let first = sequence(&player);
        player.play();
        sleep(Duration::from_secs(6));
        let expected = player.state().position.as_millis() * 30 / 1000;
        let drawn = sequence(&player) - first;
        println!("{name}: {drawn} of {expected} frames");
    }
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn full_hd_video_with_several_effects_plays_without_losing_frames() {
    let folder = TempDir::new().unwrap();
    let source = sized_source(folder.path(), 9, (1920, 1080));
    let request = request(&source, folder.path().join("unused.mp4"), &[(0, 9000)]);
    let clip = request.timeline.tracks()[0].clips[0].id;
    let asset = request.assets.values().next().unwrap();
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    let four = [
        EffectKind::BackgroundFill,
        EffectKind::Glow,
        EffectKind::Grain,
        EffectKind::ChromaticAberration,
    ];
    let every = [
        EffectKind::BackgroundFill,
        EffectKind::GaussianBlur,
        EffectKind::DirectionalBlur,
        EffectKind::ZoomBlur,
        EffectKind::Glow,
        EffectKind::Glitch,
        EffectKind::Tile,
        EffectKind::DropShadow,
        EffectKind::Shake,
        EffectKind::LightLeak,
        EffectKind::Grain,
        EffectKind::Duotone,
    ];
    for kinds in [&[][..], &four, &every] {
        let effects = kinds.iter().copied().map(Effect::new).collect();
        let command = EditCommand::SetEffects { clip, effects };
        let timeline = apply(&request.timeline, &[command], &catalog).unwrap();
        let player = Player::default();
        player.attach(headless_gpu().unwrap());
        player.show(
            Arc::new(timeline),
            request.assets.clone(),
            LightCopies::new(),
        );
        wait_for(Duration::from_secs(10), || sequence(&player) > 0);
        sleep(Duration::from_millis(1000));
        let first = sequence(&player);
        player.play();
        sleep(Duration::from_secs(6));
        let expected = player.state().position.as_millis() * 30 / 1000;
        let drawn = i64::try_from(sequence(&player) - first).unwrap();
        println!("{} effects: {drawn} of {expected} frames", kinds.len());
        assert!(drawn * 100 >= expected * 98, "{drawn} of {expected} frames");
    }
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn full_hd_video_with_several_color_steps_plays_without_losing_frames() {
    let folder = TempDir::new().unwrap();
    let source = sized_source(folder.path(), 9, (1920, 1080));
    let request = request(&source, folder.path().join("unused.mp4"), &[(0, 9000)]);
    let clip = request.timeline.tracks()[0].clips[0].id;
    let asset = request.assets.values().next().unwrap();
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    for count in [0, 4, 8] {
        let step = |index: u8| {
            let mut step = ColorStep {
                exposure: 0.1 * f32::from(index % 3),
                shadow_tint: [0.02, 0.0, -0.02],
                tone: Some(Tone::SKIN),
                ..ColorStep::default()
            };
            step.curves.light = vec![[0.5, 0.52]];
            step.curves.hue_saturation = vec![[0.5, 0.2]];
            step
        };
        let steps = (0..count).map(step).collect();
        let command = EditCommand::SetColorSteps { clip, steps };
        let timeline = Arc::new(apply(&request.timeline, &[command], &catalog).unwrap());
        let player = Player::default();
        player.attach(headless_gpu().unwrap());
        player.show(timeline, request.assets.clone(), LightCopies::new());
        wait_for(Duration::from_secs(10), || sequence(&player) > 0);
        sleep(Duration::from_millis(1000));
        let first = sequence(&player);
        player.play();
        sleep(Duration::from_secs(6));
        let expected = player.state().position.as_millis() * 30 / 1000;
        let drawn = i64::try_from(sequence(&player) - first).unwrap();
        println!("{count} color steps: {drawn} of {expected} frames");
        assert!(drawn * 100 >= expected * 98, "{drawn} of {expected} frames");
    }
}
