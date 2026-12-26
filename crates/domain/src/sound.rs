use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub const BANDS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SoundEffects {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equalizer: Option<Equalizer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub de_esser: Option<DeEsser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compressor: Option<Compressor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reverb: Option<Reverb>,
    pub pan: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Gate {
    pub threshold_db: f32,
    pub release_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Band {
    pub hz: f32,
    pub gain_db: f32,
    pub sharpness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Equalizer {
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub bands: [Band; BANDS],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DeEsser {
    pub hz: f32,
    pub reduction_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Compressor {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Reverb {
    pub seconds: f32,
    pub amount: f32,
}

impl Gate {
    const THRESHOLD: RangeInclusive<f32> = -80.0..=0.0;
    const RELEASE: RangeInclusive<f32> = 20.0..=1000.0;

    fn is_valid(self) -> bool {
        Self::THRESHOLD.contains(&self.threshold_db) && Self::RELEASE.contains(&self.release_ms)
    }
}

impl Band {
    const HZ: RangeInclusive<f32> = 20.0..=20_000.0;
    const GAIN: RangeInclusive<f32> = -24.0..=24.0;
    const SHARPNESS: RangeInclusive<f32> = 0.3..=6.0;

    fn is_valid(self) -> bool {
        Self::HZ.contains(&self.hz)
            && Self::GAIN.contains(&self.gain_db)
            && Self::SHARPNESS.contains(&self.sharpness)
    }
}

impl Equalizer {
    pub const NO_LOW_CUT: f32 = 20.0;
    pub const NO_HIGH_CUT: f32 = 20_000.0;

    fn is_valid(&self) -> bool {
        (Self::NO_LOW_CUT..=2000.0).contains(&self.low_cut_hz)
            && (1000.0..=Self::NO_HIGH_CUT).contains(&self.high_cut_hz)
            && self.bands.into_iter().all(Band::is_valid)
    }
}

impl DeEsser {
    fn is_valid(self) -> bool {
        (3000.0..=12_000.0).contains(&self.hz) && (0.0..=24.0).contains(&self.reduction_db)
    }
}

impl Compressor {
    fn is_valid(self) -> bool {
        (-60.0..=0.0).contains(&self.threshold_db)
            && (1.0..=20.0).contains(&self.ratio)
            && (0.1..=200.0).contains(&self.attack_ms)
            && (10.0..=1000.0).contains(&self.release_ms)
            && (0.0..=24.0).contains(&self.makeup_db)
    }
}

impl Reverb {
    fn is_valid(self) -> bool {
        (0.1..=5.0).contains(&self.seconds) && (0.0..=1.0).contains(&self.amount)
    }
}

impl SoundEffects {
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.gate.is_none_or(Gate::is_valid)
            && self.equalizer.is_none_or(|equalizer| equalizer.is_valid())
            && self.de_esser.is_none_or(DeEsser::is_valid)
            && self.compressor.is_none_or(Compressor::is_valid)
            && self.reverb.is_none_or(Reverb::is_valid)
            && (-1.0..=1.0).contains(&self.pan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{Sound, TrackState};

    #[test]
    fn projects_from_before_the_effects_still_load() {
        let old = r#"{"gain_db":0.0,"fade_in":0,"fade_out":0}"#;
        let sound: Sound = serde_json::from_str(old).unwrap();
        assert!(sound.effects.is_neutral());
        let state: TrackState = serde_json::from_str(r#"{"gain_db":-3.0}"#).unwrap();
        assert!(state.effects.is_neutral());
        let saved = serde_json::to_string(&sound).unwrap();
        assert!(!saved.contains("effects"), "{saved}");
    }

    #[test]
    fn values_that_are_not_finite_or_leave_their_range_are_refused() {
        let gate = |threshold_db, release_ms| SoundEffects {
            gate: Some(Gate {
                threshold_db,
                release_ms,
            }),
            ..SoundEffects::default()
        };
        assert!(gate(-40.0, 100.0).is_valid());
        for wrong in [
            gate(f32::NAN, 100.0),
            gate(-40.0, f32::INFINITY),
            gate(1.0, 100.0),
            gate(-40.0, 0.0),
        ] {
            assert!(!wrong.is_valid(), "{wrong:?}");
        }
        for pan in [f32::NAN, 1.5, f32::NEG_INFINITY] {
            let effects = SoundEffects {
                pan,
                ..SoundEffects::default()
            };
            assert!(!effects.is_valid(), "{pan}");
        }
        let reverb: SoundEffects =
            serde_json::from_str(r#"{"reverb":{"seconds":1e300,"amount":0.5}}"#).unwrap();
        assert!(!reverb.is_valid());
    }
}
