use crate::animated::{Animated, Easing, Keyframe};
use crate::ids::EffectId;
use crate::time::TimeCode;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_EFFECTS: usize = 12;
const FLASH: TimeCode = TimeCode::from_millis(300);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    Add,
    Darken,
    Lighten,
    Difference,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    BackgroundFill,
    GaussianBlur,
    DirectionalBlur,
    ZoomBlur,
    Sharpen,
    Glow,
    Vignette,
    Grain,
    ChromaticAberration,
    Glitch,
    Mirror,
    Tile,
    Crop,
    RoundedCorners,
    Border,
    DropShadow,
    Shake,
    LightLeak,
    Flash,
    Duotone,
    Outline,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EffectParameter {
    Amount,
    Size,
    Softness,
    Threshold,
    Opacity,
    Shade,
    Angle,
    Distance,
    Speed,
    Count,
    Position,
    X,
    Y,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    pub parameter: EffectParameter,
    pub least: f32,
    pub most: f32,
    pub usual: f32,
}

const fn setting(parameter: EffectParameter, least: f32, most: f32, usual: f32) -> Setting {
    Setting {
        parameter,
        least,
        most,
        usual,
    }
}

const fn percent(parameter: EffectParameter, usual: f32) -> Setting {
    setting(parameter, 0.0, 100.0, usual)
}

const fn angle(usual: f32) -> Setting {
    setting(EffectParameter::Angle, -180.0, 180.0, usual)
}

impl EffectKind {
    pub const fn settings(self) -> &'static [Setting] {
        use EffectParameter as P;
        match self {
            Self::BackgroundFill => &const { [percent(P::Amount, 60.0), percent(P::Shade, 20.0)] },
            Self::GaussianBlur => &const { [percent(P::Amount, 20.0)] },
            Self::DirectionalBlur => &const { [percent(P::Amount, 30.0), angle(0.0)] },
            Self::ZoomBlur => {
                &const {
                    [
                        percent(P::Amount, 30.0),
                        percent(P::X, 50.0),
                        percent(P::Y, 50.0),
                    ]
                }
            }
            Self::Sharpen => &const { [percent(P::Amount, 40.0)] },
            Self::Glow => {
                &const {
                    [
                        percent(P::Amount, 50.0),
                        percent(P::Size, 40.0),
                        percent(P::Threshold, 60.0),
                    ]
                }
            }
            Self::Vignette => {
                &const {
                    [
                        percent(P::Amount, 50.0),
                        percent(P::Size, 50.0),
                        percent(P::Softness, 50.0),
                    ]
                }
            }
            Self::Grain => &const { [percent(P::Amount, 25.0), percent(P::Size, 10.0)] },
            Self::ChromaticAberration => &const { [percent(P::Amount, 30.0)] },
            Self::Glitch => &const { [percent(P::Amount, 50.0), percent(P::Speed, 50.0)] },
            Self::Mirror => &const { [angle(0.0), percent(P::Position, 50.0)] },
            Self::Tile => &const { [setting(P::Count, 1.0, 10.0, 3.0)] },
            Self::Crop => {
                &const {
                    [
                        percent(P::Left, 0.0),
                        percent(P::Right, 0.0),
                        percent(P::Top, 0.0),
                        percent(P::Bottom, 0.0),
                        percent(P::Softness, 0.0),
                    ]
                }
            }
            Self::RoundedCorners => &const { [percent(P::Size, 15.0)] },
            Self::Border | Self::Outline => &const { [percent(P::Size, 10.0)] },
            Self::DropShadow => {
                &const {
                    [
                        percent(P::Distance, 20.0),
                        angle(45.0),
                        percent(P::Softness, 30.0),
                        percent(P::Opacity, 60.0),
                    ]
                }
            }
            Self::Shake => &const { [percent(P::Amount, 30.0), percent(P::Speed, 50.0)] },
            Self::LightLeak => &const { [percent(P::Amount, 60.0), percent(P::Speed, 30.0)] },
            Self::Flash | Self::Duotone => &const { [percent(P::Amount, 100.0)] },
        }
    }

    pub const fn usual_colors(self) -> &'static [[u8; 3]] {
        match self {
            Self::Border | Self::Flash | Self::Outline => &[[255, 255, 255]],
            Self::DropShadow => &[[0, 0, 0]],
            Self::LightLeak => &[[255, 140, 50]],
            Self::Duotone => &[[36, 22, 92], [255, 214, 140]],
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Effect {
    pub id: EffectId,
    pub kind: EffectKind,
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub values: BTreeMap<EffectParameter, Animated>,
    #[serde(default)]
    pub colors: Vec<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectPreset {
    pub name: String,
    pub effects: Vec<Effect>,
}

const fn enabled() -> bool {
    true
}

impl Effect {
    pub fn new(kind: EffectKind) -> Self {
        let mut values: BTreeMap<_, _> = kind
            .settings()
            .iter()
            .map(|setting| (setting.parameter, Animated::Fixed(setting.usual)))
            .collect();
        if kind == EffectKind::Flash {
            let frame = |at, value| Keyframe {
                at,
                value,
                easing: Easing::EaseOut,
            };
            let fading = vec![frame(TimeCode::ZERO, 100.0), frame(FLASH, 0.0)];
            values.insert(EffectParameter::Amount, Animated::Keyframes(fading));
        }
        Self {
            id: EffectId::generate(),
            kind,
            enabled: true,
            values,
            colors: kind.usual_colors().to_vec(),
        }
    }

    pub fn value(&self, setting: &Setting) -> Animated {
        self.values
            .get(&setting.parameter)
            .cloned()
            .unwrap_or(Animated::Fixed(setting.usual))
    }

    pub fn sample(&self, parameter: EffectParameter, at: TimeCode) -> f32 {
        let found = self.kind.settings().iter();
        found
            .filter(|setting| setting.parameter == parameter)
            .map(|setting| match self.values.get(&parameter) {
                Some(value) => value.sample(at),
                None => setting.usual,
            })
            .sum()
    }

    pub fn color(&self, index: usize) -> [u8; 3] {
        let usual = self.kind.usual_colors().get(index);
        let chosen = self.colors.get(index).or(usual);
        chosen.copied().unwrap_or_default()
    }

    pub(crate) fn is_valid(&self) -> bool {
        let settings = self.kind.settings();
        self.colors.len() <= self.kind.usual_colors().len()
            && self.values.iter().all(|(parameter, value)| {
                settings.iter().any(|setting| {
                    setting.parameter == *parameter
                        && value.stays_within(&(setting.least..=setting.most))
                })
            })
    }
}

pub(crate) fn is_valid_stack(effects: &[Effect]) -> bool {
    let repeated = |(index, effect): (usize, &Effect)| {
        effects[..index].iter().any(|other| other.id == effect.id)
    };
    effects.len() <= MAX_EFFECTS
        && effects.iter().all(Effect::is_valid)
        && !effects.iter().enumerate().any(repeated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_effect_is_valid_and_survives_saving() {
        for kind in [
            EffectKind::Flash,
            EffectKind::Duotone,
            EffectKind::DropShadow,
        ] {
            let effect = Effect::new(kind);
            assert!(effect.is_valid());
            let saved = serde_json::to_string(&effect).unwrap();
            assert_eq!(serde_json::from_str::<Effect>(&saved).unwrap(), effect);
        }
    }

    #[test]
    fn values_that_are_missing_in_a_saved_effect_are_the_usual_ones() {
        let id = EffectId::generate();
        let saved = format!(r#"{{"id":"{id}","kind":"glow","values":{{"size":80}}}}"#);
        let effect: Effect = serde_json::from_str(&saved).unwrap();
        assert!(effect.enabled && effect.is_valid());
        let value = |parameter| effect.sample(parameter, TimeCode::ZERO);
        assert!((value(EffectParameter::Size) - 80.0).abs() < 1e-4);
        assert!((value(EffectParameter::Threshold) - 60.0).abs() < 1e-4);
    }

    #[test]
    fn a_stack_refuses_foreign_settings_wrong_values_and_repeated_effects() {
        let blur = Effect::new(EffectKind::GaussianBlur);
        assert!(is_valid_stack(std::slice::from_ref(&blur)));
        assert!(!is_valid_stack(&[blur.clone(), blur.clone()]));
        let with = |parameter, value| {
            let mut effect = blur.clone();
            effect.values.insert(parameter, Animated::Fixed(value));
            is_valid_stack(&[effect])
        };
        assert!(with(EffectParameter::Amount, 100.0));
        assert!(!with(EffectParameter::Amount, 101.0));
        assert!(!with(EffectParameter::Angle, 10.0));
        let many = std::iter::repeat_with(|| Effect::new(EffectKind::Grain));
        assert!(!is_valid_stack(
            &many.take(MAX_EFFECTS + 1).collect::<Vec<_>>()
        ));
    }
}
