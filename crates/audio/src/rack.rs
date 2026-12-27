mod dynamics;
mod filter;
mod reverb;

use crate::SAMPLE_RATE;
use domain::{Equalizer, SoundEffects};
use dynamics::{Compression, DeEssing, Gating};
use filter::Biquad;
use reverb::Room;

const LOUDEST: f32 = 16.0;
const FILTER_RING: usize = 12_000;
const DETECTOR: usize = 24_000;
const TIME_CONSTANTS: f32 = 5.0;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the domain keeps every time below a few seconds"
)]
fn frames_of(millis: f32) -> usize {
    (millis.max(0.0) * 48.0) as usize
}

fn coefficient(millis: f32) -> f32 {
    1.0 - (-1.0 / (millis * 48.0)).exp()
}

fn decibels(level: f32) -> f32 {
    20.0 * level.max(1e-9).log10()
}

fn loudest(frame: [f32; 2]) -> f32 {
    frame[0].abs().max(frame[1].abs())
}

#[derive(Debug)]
pub struct SoundRack {
    gate: Option<Gating>,
    filters: Vec<Biquad>,
    de_esser: Option<DeEssing>,
    compressor: Option<Compression>,
    room: Option<Room>,
    sides: Option<[f32; 2]>,
}

fn filters(equalizer: &Equalizer) -> Vec<Biquad> {
    const STEEP: [f32; 2] = [0.541_2, 1.306_6];
    let mut filters = Vec::new();
    if equalizer.low_cut_hz > Equalizer::NO_LOW_CUT {
        filters.extend(STEEP.map(|sharpness| Biquad::low_cut(equalizer.low_cut_hz, sharpness)));
    }
    let bands = equalizer
        .bands
        .iter()
        .filter(|band| band.gain_db.abs() > 0.0);
    filters.extend(bands.map(|band| Biquad::bell(band.hz, band.gain_db, band.sharpness)));
    if equalizer.high_cut_hz < Equalizer::NO_HIGH_CUT {
        filters.extend(STEEP.map(|sharpness| Biquad::high_cut(equalizer.high_cut_hz, sharpness)));
    }
    filters
}

fn sides(pan: f32) -> Option<[f32; 2]> {
    let away = |amount: f32| {
        let turn = amount.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
        turn.cos().max(0.0)
    };
    (pan.abs() > 0.0).then(|| [away(pan), away(-pan)])
}

impl SoundRack {
    pub fn of(effects: &SoundEffects) -> Option<Self> {
        (!effects.is_neutral()).then(|| Self {
            gate: effects.gate.map(Gating::new),
            filters: effects.equalizer.as_ref().map_or_default(filters),
            de_esser: effects.de_esser.map(DeEssing::new),
            compressor: effects.compressor.map(Compression::new),
            room: effects.reverb.map(Room::new),
            sides: sides(effects.pan),
        })
    }

    pub fn tail(effects: &SoundEffects) -> usize {
        let filtered = effects.equalizer.is_some() || effects.de_esser.is_some();
        let room = effects.reverb;
        let ringing = room.map_or(0, |room| frames_of(room.seconds * 1000.0) + Room::LONGEST);
        ringing + if filtered { FILTER_RING } else { 0 }
    }

    pub fn settling(effects: &SoundEffects) -> usize {
        let gate = effects.gate.map_or(0, |gate| frames_of(gate.release_ms));
        let compressor = effects.compressor.map_or(0, |compressor| {
            let slowest = compressor.release_ms.max(compressor.attack_ms);
            frames_of(slowest * TIME_CONSTANTS)
        });
        let detects = effects.gate.is_some() || effects.compressor.is_some();
        gate + compressor + if detects { DETECTOR } else { 0 } + Self::tail(effects)
    }

    pub fn process(&mut self, samples: &mut [[f32; 2]]) {
        for value in samples.iter_mut().flatten() {
            *value = if value.is_finite() {
                value.clamp(-LOUDEST, LOUDEST)
            } else {
                0.0
            };
        }
        if let Some(gate) = &mut self.gate {
            gate.process(samples);
        }
        for filter in &mut self.filters {
            filter.process(samples);
        }
        if let Some(de_esser) = &mut self.de_esser {
            de_esser.process(samples);
        }
        if let Some(compressor) = &mut self.compressor {
            compressor.process(samples);
        }
        if let Some(room) = &mut self.room {
            room.process(samples);
        }
        if let Some([left, right]) = self.sides {
            for frame in samples {
                *frame = [frame[0] * left, frame[1] * right];
            }
        }
    }
}

const _: () = assert!(SAMPLE_RATE == 48_000);

#[cfg(test)]
mod tests;
