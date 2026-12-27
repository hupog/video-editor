#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use render::{Compositor, TextEngine, headless_gpu};
use std::path::PathBuf;
use std::time::Instant;

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn what_draws_a_canvas_is_ready_soon() {
    let started = Instant::now();
    let gpu = headless_gpu().unwrap();
    println!("graphics card: {:?}", started.elapsed());
    for _ in 0..3 {
        let started = Instant::now();
        let compositor = Compositor::new(gpu.clone(), (1080, 1920));
        println!("compositor: {:?}", started.elapsed());
        drop(compositor);
        let started = Instant::now();
        let texts = TextEngine::new(PathBuf::default());
        println!("fonts: {:?}", started.elapsed());
        drop(texts);
    }
}
