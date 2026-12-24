#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

mod common;

use common::{flashing_source, ms, request};
use domain::PlaybackEngine;
use pipeline::Player;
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
    player.show(Arc::clone(&request.timeline), request.assets.clone());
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
