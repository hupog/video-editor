use super::filter::Biquad;
use super::{coefficient, decibels, frames_of, loudest};
use crate::level;
use domain::{Compressor, DeEsser, Gate};

const DETECTOR_MS: f32 = 20.0;

#[derive(Debug)]
struct Peak {
    level: f32,
    keeps: f32,
}

impl Peak {
    fn new() -> Self {
        Self {
            level: 0.0,
            keeps: 1.0 - coefficient(DETECTOR_MS),
        }
    }

    fn hear(&mut self, frame: [f32; 2]) -> f32 {
        let fallen = self.level * self.keeps;
        self.level = loudest(frame).max(if fallen < 1e-9 { 0.0 } else { fallen });
        self.level
    }
}

#[derive(Debug)]
pub(super) struct Gating {
    peak: Peak,
    opens: f32,
    closes: f32,
    waiting: usize,
    gain: f32,
    lowers: f32,
}

impl Gating {
    const APART_DB: f32 = 4.0;
    const HOLD_MS: f32 = 50.0;
    const RAISES: f32 = 1.0 / 48.0;

    pub(super) fn new(gate: Gate) -> Self {
        Self {
            peak: Peak::new(),
            opens: level(gate.threshold_db),
            closes: level(gate.threshold_db - Self::APART_DB),
            waiting: 0,
            gain: 0.0,
            lowers: 1.0 / (gate.release_ms.max(1.0) * 48.0),
        }
    }

    pub(super) fn process(&mut self, samples: &mut [[f32; 2]]) {
        for frame in samples {
            let level = self.peak.hear(*frame);
            if level >= self.opens || self.waiting > 0 && level >= self.closes {
                self.waiting = frames_of(Self::HOLD_MS);
            } else {
                self.waiting = self.waiting.saturating_sub(1);
            }
            self.gain = if self.waiting > 0 {
                (self.gain + Self::RAISES).min(1.0)
            } else {
                (self.gain - self.lowers).max(0.0)
            };
            *frame = frame.map(|value| value * self.gain);
        }
    }
}

#[derive(Debug)]
pub(super) struct Compression {
    peak: Peak,
    threshold_db: f32,
    slope: f32,
    attack: f32,
    release: f32,
    makeup_db: f32,
    reduction_db: f32,
}

impl Compression {
    const KNEE_DB: f32 = 6.0;

    pub(super) fn new(compressor: Compressor) -> Self {
        Self {
            peak: Peak::new(),
            threshold_db: compressor.threshold_db,
            slope: 1.0 - 1.0 / compressor.ratio.max(1.0),
            attack: coefficient(compressor.attack_ms.max(0.1)),
            release: coefficient(compressor.release_ms.max(1.0)),
            makeup_db: compressor.makeup_db,
            reduction_db: 0.0,
        }
    }

    fn wanted(&self, level: f32) -> f32 {
        let over = decibels(level) - self.threshold_db;
        let half = Self::KNEE_DB / 2.0;
        if over <= -half {
            0.0
        } else if over >= half {
            self.slope * over
        } else {
            self.slope * (over + half).powi(2) / (2.0 * Self::KNEE_DB)
        }
    }

    pub(super) fn process(&mut self, samples: &mut [[f32; 2]]) {
        for frame in samples {
            let level = self.peak.hear(*frame);
            let wanted = self.wanted(level);
            let speed = if wanted > self.reduction_db {
                self.attack
            } else {
                self.release
            };
            self.reduction_db += (wanted - self.reduction_db) * speed;
            if self.reduction_db < 1e-6 {
                self.reduction_db = 0.0;
            }
            let gain = crate::level(self.makeup_db - self.reduction_db);
            *frame = frame.map(|value| value * gain);
        }
    }
}

#[derive(Debug)]
pub(super) struct DeEssing {
    band: Biquad,
    reduction_db: f32,
    hiss: f32,
    whole: f32,
    amount: f32,
    follows: f32,
    moves: f32,
}

impl DeEssing {
    const SHARPNESS: f32 = 0.7;
    const VOICED: f32 = 0.1;
    const HISSING: f32 = 0.4;
    const FOLLOWS_MS: f32 = 5.0;
    const MOVES_MS: f32 = 2.0;

    pub(super) fn new(de_esser: DeEsser) -> Self {
        Self {
            band: Biquad::only(de_esser.hz, Self::SHARPNESS),
            reduction_db: de_esser.reduction_db,
            hiss: 0.0,
            whole: 0.0,
            amount: 0.0,
            follows: coefficient(Self::FOLLOWS_MS),
            moves: coefficient(Self::MOVES_MS),
        }
    }

    pub(super) fn process(&mut self, samples: &mut [[f32; 2]]) {
        let follow = |energy: &mut f32, frame: [f32; 2], speed: f32| {
            let now = frame[0] * frame[0] + frame[1] * frame[1];
            *energy += (now - *energy) * speed;
            if *energy < 1e-18 {
                *energy = 0.0;
            }
        };
        for frame in samples {
            let hiss = self.band.step(*frame);
            follow(&mut self.hiss, hiss, self.follows);
            follow(&mut self.whole, *frame, self.follows);
            let share = self.hiss / self.whole.max(1e-12);
            let wanted = (share - Self::VOICED) / (Self::HISSING - Self::VOICED);
            self.amount += (wanted.clamp(0.0, 1.0) - self.amount) * self.moves;
            let taken = level(-self.reduction_db * self.amount) - 1.0;
            *frame = [frame[0] + hiss[0] * taken, frame[1] + hiss[1] * taken];
        }
    }
}
