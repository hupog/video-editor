mod curves;
mod looks;
mod measure;
mod seen;

pub use curves::{ColorCurves, curve_value};
pub use looks::{ColorLook, LookBase, ready_looks};
pub use measure::ColorMeasure;

use crate::ids::ColorStepId;
use crate::timeline::Mask;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub const MAX_COLOR_STEPS: usize = 8;
const LONGEST_NAME: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CameraLog {
    #[default]
    None,
    SLog3,
    CLog3,
    VLog,
    DLog,
}

impl CameraLog {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes the field by reference"
    )]
    pub(crate) fn is_none(&self) -> bool {
        *self == Self::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Tone {
    pub hue: f32,
    pub width: f32,
    pub saturation: [f32; 2],
    pub light: [f32; 2],
    pub softness: f32,
    pub inverted: bool,
}

impl Default for Tone {
    fn default() -> Self {
        Self {
            hue: 0.0,
            width: 360.0,
            saturation: [0.0, 1.0],
            light: [0.0, 1.0],
            softness: 0.3,
            inverted: false,
        }
    }
}

impl Tone {
    pub const SKIN: Self = Self {
        hue: 22.0,
        width: 44.0,
        saturation: [0.15, 0.75],
        light: [0.15, 0.95],
        softness: 0.3,
        inverted: false,
    };
    pub const SKY: Self = Self {
        hue: 210.0,
        width: 70.0,
        saturation: [0.12, 1.0],
        light: [0.25, 1.0],
        softness: 0.3,
        inverted: false,
    };

    #[must_use]
    pub fn around([hue, saturation, light]: [f32; 3]) -> Self {
        let near = |value: f32, reach: f32| [(value - reach).max(0.0), (value + reach).min(1.0)];
        let is_gray = saturation < 0.06;
        Self {
            hue,
            width: if is_gray { 360.0 } else { 36.0 },
            saturation: if is_gray {
                [0.0, 0.1]
            } else {
                near(saturation, 0.3)
            },
            light: near(light, 0.35),
            ..Self::default()
        }
    }

    fn is_valid(&self) -> bool {
        let is_range = |[low, high]: [f32; 2]| 0.0 <= low && low <= high && high <= 1.0;
        (0.0..=360.0).contains(&self.hue)
            && (0.0..=360.0).contains(&self.width)
            && is_range(self.saturation)
            && is_range(self.light)
            && (0.0..=1.0).contains(&self.softness)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ColorStep {
    pub id: ColorStepId,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub look: String,
    pub enabled: bool,
    pub strength: f32,
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub shadows: f32,
    pub highlights: f32,
    pub shadow_tint: [f32; 3],
    pub midtone_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
    #[serde(skip_serializing_if = "ColorCurves::is_flat")]
    pub curves: ColorCurves,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
}

impl Default for ColorStep {
    fn default() -> Self {
        Self {
            id: ColorStepId::generate(),
            name: String::new(),
            look: String::new(),
            enabled: true,
            strength: 1.0,
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: 0.0,
            tint: 0.0,
            shadows: 0.0,
            highlights: 0.0,
            shadow_tint: [0.0; 3],
            midtone_tint: [0.0; 3],
            highlight_tint: [0.0; 3],
            curves: ColorCurves::default(),
            tone: None,
            mask: None,
        }
    }
}

const EXPOSURES: RangeInclusive<f32> = -3.0..=3.0;
const FACTORS: RangeInclusive<f32> = 0.0..=2.0;
const BALANCES: RangeInclusive<f32> = -0.5..=0.5;
const LIFTS: RangeInclusive<f32> = -2.0..=2.0;
const TINTS: RangeInclusive<f32> = -0.25..=0.25;

impl ColorStep {
    pub const BALANCE: &str = "balance";
    pub const MATCH: &str = "match";

    pub fn named(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    fn tints(&self) -> impl Iterator<Item = f32> {
        [self.shadow_tint, self.midtone_tint, self.highlight_tint]
            .into_iter()
            .flatten()
    }

    #[expect(
        clippy::float_cmp,
        reason = "an untouched value is exactly the starting one"
    )]
    pub fn is_neutral(&self) -> bool {
        self.strength == 0.0
            || [self.contrast, self.saturation] == [1.0; 2]
                && [
                    self.exposure,
                    self.temperature,
                    self.tint,
                    self.shadows,
                    self.highlights,
                ] == [0.0; 5]
                && self.tints().all(|value| value == 0.0)
                && self.curves.is_flat()
    }

    pub(crate) fn is_valid(&self) -> bool {
        let within = |values: &[f32], range: &RangeInclusive<f32>| {
            values.iter().all(|value| range.contains(value))
        };
        [&self.name, &self.look]
            .iter()
            .all(|name| name.chars().count() <= LONGEST_NAME)
            && (0.0..=1.0).contains(&self.strength)
            && EXPOSURES.contains(&self.exposure)
            && within(&[self.contrast, self.saturation], &FACTORS)
            && within(&[self.temperature, self.tint], &BALANCES)
            && within(&[self.shadows, self.highlights], &LIFTS)
            && self.tints().all(|value| TINTS.contains(&value))
            && self.curves.is_valid()
            && self.tone.as_ref().is_none_or(Tone::is_valid)
            && self.mask.as_ref().is_none_or(Mask::is_valid)
    }
}

pub(crate) fn are_valid_steps(steps: &[ColorStep]) -> bool {
    let is_repeated =
        |(index, step): (usize, &ColorStep)| steps[..index].iter().any(|other| other.id == step.id);
    steps.len() <= MAX_COLOR_STEPS
        && steps.iter().all(ColorStep::is_valid)
        && !steps.iter().enumerate().any(is_repeated)
}

pub fn hue_saturation_light([red, green, blue]: [f32; 3]) -> [f32; 3] {
    let most = red.max(green).max(blue);
    let span = most - red.min(green).min(blue);
    let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    if span <= f32::EPSILON {
        return [0.0, 0.0, light];
    }
    let sixth = if most <= red {
        ((green - blue) / span).rem_euclid(6.0)
    } else if most <= green {
        (blue - red) / span + 2.0
    } else {
        (red - green) / span + 4.0
    };
    [(sixth * 60.0).min(360.0), span / most, light]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_neutral_until_something_changes_and_survives_saving() {
        let mut step = ColorStep::named("Piel");
        assert!(step.is_neutral() && step.is_valid());
        step.tone = Some(Tone::SKIN);
        assert!(step.is_neutral());
        step.curves.hue_saturation = vec![[0.3, 0.5]];
        assert!(!step.is_neutral() && step.is_valid());
        let saved = serde_json::to_string(&step).unwrap();
        assert_eq!(serde_json::from_str::<ColorStep>(&saved).unwrap(), step);
        step.strength = 0.0;
        assert!(step.is_neutral());
    }

    #[test]
    fn missing_values_of_a_saved_step_are_the_untouched_ones() {
        let step: ColorStep = serde_json::from_str(r#"{"exposure": 0.5}"#).unwrap();
        assert!(step.enabled && step.is_valid() && !step.is_neutral());
        assert!((step.contrast - 1.0).abs() < f32::EPSILON);
        assert!(serde_json::from_str::<ColorStep>(r#"{"brillo": 1}"#).is_err());
    }

    #[test]
    fn steps_refuse_wrong_values_repeated_ids_and_too_many() {
        let step = ColorStep::default();
        assert!(!are_valid_steps(&[step.clone(), step.clone()]));
        let many: Vec<_> = (0..=MAX_COLOR_STEPS)
            .map(|_| ColorStep::default())
            .collect();
        assert!(!are_valid_steps(&many) && are_valid_steps(&many[1..]));
        let wrong = [
            ColorStep {
                exposure: f32::NAN,
                ..step.clone()
            },
            ColorStep {
                temperature: 0.6,
                ..step.clone()
            },
            ColorStep {
                tone: Some(Tone {
                    saturation: [0.8, 0.2],
                    ..Tone::SKY
                }),
                ..step.clone()
            },
            ColorStep {
                name: "a".repeat(LONGEST_NAME + 1),
                ..step
            },
        ];
        for step in wrong {
            assert!(!step.is_valid(), "{step:?}");
        }
    }

    #[test]
    fn colors_have_the_hue_of_the_wheel_and_the_eyedropper_surrounds_them() {
        for (color, hue) in [
            ([1.0, 0.0, 0.0], 0.0),
            ([0.0, 1.0, 0.0], 120.0),
            ([0.0, 0.0, 1.0], 240.0),
            ([1.0, 0.0, 0.5], 330.0),
        ] {
            assert!((hue_saturation_light(color)[0] - hue).abs() < 1e-3);
        }
        let skin = hue_saturation_light([0.8, 0.6, 0.48]);
        assert!((skin[0] - Tone::SKIN.hue).abs() < Tone::SKIN.width / 2.0);
        let tone = Tone::around(skin);
        assert!(tone.is_valid() && tone.width < 90.0);
        assert!(Tone::around([0.0, 0.0, 0.5]).width > 359.0);
        assert!(Tone::SKIN.is_valid() && Tone::SKY.is_valid());
    }
}
