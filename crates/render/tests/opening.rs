use render::headless_gpu;
use std::sync::mpsc::channel;
use std::time::Duration;

const AT_ONCE: usize = 8;
const ROUNDS: usize = 6;
const PATIENCE: Duration = Duration::from_secs(60);

#[test]
fn the_graphics_card_can_be_opened_from_many_threads_at_once() {
    let (opened, finished) = channel();
    for _ in 0..AT_ONCE {
        let opened = opened.clone();
        std::thread::spawn(move || {
            for _ in 0..ROUNDS {
                let is_open = headless_gpu().is_ok();
                if opened.send(is_open).is_err() {
                    return;
                }
            }
        });
    }
    for _ in 0..AT_ONCE * ROUNDS {
        let is_open = finished.recv_timeout(PATIENCE);
        assert_eq!(is_open, Ok(true), "opening the graphics card never ended");
    }
}
