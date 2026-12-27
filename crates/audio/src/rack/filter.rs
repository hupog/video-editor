use crate::SAMPLE_RATE;
use std::f64::consts::TAU;

const HIGHEST: f64 = 23_000.0;
const SILENT: f64 = 1e-18;

#[derive(Clone, Debug)]
pub(super) struct Biquad {
    ahead: [f64; 3],
    back: [f64; 2],
    state: [[f64; 2]; 2],
}

struct Shape {
    cosine: f64,
    alpha: f64,
}

impl Shape {
    fn new(hz: f32, sharpness: f32) -> Self {
        let turn = TAU * f64::from(hz).clamp(10.0, HIGHEST) / f64::from(SAMPLE_RATE);
        Self {
            cosine: turn.cos(),
            alpha: turn.sin() / (2.0 * f64::from(sharpness).max(0.1)),
        }
    }
}

impl Biquad {
    fn new(ahead: [f64; 3], back: [f64; 3]) -> Self {
        Self {
            ahead: ahead.map(|value| value / back[0]),
            back: [back[1] / back[0], back[2] / back[0]],
            state: [[0.0; 2]; 2],
        }
    }

    pub(super) fn bell(hz: f32, gain_db: f32, sharpness: f32) -> Self {
        let Shape { cosine, alpha } = Shape::new(hz, sharpness);
        let gain = 10_f64.powf(f64::from(gain_db) / 40.0);
        Self::new(
            [1.0 + alpha * gain, -2.0 * cosine, 1.0 - alpha * gain],
            [1.0 + alpha / gain, -2.0 * cosine, 1.0 - alpha / gain],
        )
    }

    pub(super) fn low_cut(hz: f32, sharpness: f32) -> Self {
        let Shape { cosine, alpha } = Shape::new(hz, sharpness);
        let edge = f64::midpoint(1.0, cosine);
        Self::new(
            [edge, -2.0 * edge, edge],
            [1.0 + alpha, -2.0 * cosine, 1.0 - alpha],
        )
    }

    pub(super) fn high_cut(hz: f32, sharpness: f32) -> Self {
        let Shape { cosine, alpha } = Shape::new(hz, sharpness);
        let edge = f64::midpoint(1.0, -cosine);
        Self::new(
            [edge, 2.0 * edge, edge],
            [1.0 + alpha, -2.0 * cosine, 1.0 - alpha],
        )
    }

    pub(super) fn only(hz: f32, sharpness: f32) -> Self {
        let Shape { cosine, alpha } = Shape::new(hz, sharpness);
        Self::new(
            [alpha, 0.0, -alpha],
            [1.0 + alpha, -2.0 * cosine, 1.0 - alpha],
        )
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "samples are kept as f32 between effects"
    )]
    pub(super) fn step(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let mut output = [0.0; 2];
        for ((state, value), output) in self.state.iter_mut().zip(frame).zip(&mut output) {
            let value = f64::from(value);
            let filtered = self.ahead[0] * value + state[0];
            let first = self.ahead[1] * value - self.back[0] * filtered + state[1];
            let second = self.ahead[2] * value - self.back[1] * filtered;
            state[0] = if first.abs() < SILENT { 0.0 } else { first };
            state[1] = if second.abs() < SILENT { 0.0 } else { second };
            *output = filtered as f32;
        }
        output
    }

    pub(super) fn process(&mut self, samples: &mut [[f32; 2]]) {
        for frame in samples {
            *frame = self.step(*frame);
        }
    }
}
