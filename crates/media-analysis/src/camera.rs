mod grey;
mod track;

use domain::{CameraMove, SeenFrame, TimeCode};
use grey::Grey;
use track::{Corner, Link, Similarity, corners, link};

const LONGEST_SIDE: usize = 360;
const LONGEST_LOSS: usize = 4;
const STILL: f32 = 0.06;

struct Seen {
    at: TimeCode,
    grey: Grey,
    corners: Vec<Corner>,
}

pub struct CameraTracker {
    size: (usize, usize),
    rotation: i32,
    factor: usize,
    anchor: Option<Seen>,
    pending: Vec<Seen>,
    frames: Vec<(TimeCode, Option<Similarity>)>,
}

impl CameraTracker {
    pub fn new(size: (usize, usize), rotation: i32) -> Self {
        Self {
            size,
            rotation: rotation.rem_euclid(360),
            factor: size.0.max(size.1).div_ceil(LONGEST_SIDE).max(1),
            anchor: None,
            pending: Vec::new(),
            frames: Vec::new(),
        }
    }

    pub fn push(&mut self, at: TimeCode, luma: &[u8], stride: usize) {
        let grey = Grey::reduced(luma, stride, self.size, self.factor);
        let corners = corners(&grey);
        self.follow(Seen { at, grey, corners });
    }

    fn follow(&mut self, seen: Seen) {
        let Some(anchor) = &self.anchor else {
            self.frames.push((seen.at, None));
            self.anchor = Some(seen);
            return;
        };
        match link(&anchor.grey, &anchor.corners, &seen.grey) {
            Link::Lost => {
                self.pending.push(seen);
                if self.pending.len() >= LONGEST_LOSS {
                    self.start_again();
                }
            }
            found => {
                let moved = match found {
                    Link::Moved(moved) if moved.reach(&seen.grey) > STILL => moved,
                    _ => Similarity::default(),
                };
                let share = moved.shared_by(self.pending.len() + 1);
                let missed = std::mem::take(&mut self.pending);
                let times = missed.iter().map(|own| own.at).chain([seen.at]);
                self.frames.extend(times.map(|at| (at, Some(share))));
                self.anchor = Some(seen);
            }
        }
    }

    fn start_again(&mut self) {
        self.anchor = None;
        for seen in std::mem::take(&mut self.pending) {
            self.follow(seen);
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes stay below the f32 integer limit"
    )]
    pub fn finish(mut self) -> Vec<SeenFrame> {
        while !self.pending.is_empty() {
            self.start_again();
        }
        let is_turned = self.rotation % 180 != 0;
        let width = if is_turned { self.size.1 } else { self.size.0 };
        let unit = self.factor as f32 / width as f32;
        let upright = |moved: Similarity| {
            let (x, y) = match self.rotation {
                90 => (-moved.y, moved.x),
                180 => (-moved.x, -moved.y),
                270 => (moved.y, -moved.x),
                _ => (moved.x, moved.y),
            };
            CameraMove {
                x: x * unit,
                y: y * unit,
                turn: moved.turn,
                growth: moved.growth,
            }
        };
        self.frames
            .iter()
            .map(|(at, moved)| SeenFrame {
                at: *at,
                moved: moved.map(upright),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
