use super::{ColorCurves, ColorStep, Tone};
use crate::animated::Animated;
use crate::ids::ColorStepId;
use crate::time::TimeCode;
use crate::timeline::{Clip, ColorAdjust, KeyScreen, Lut, Mask};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookBase {
    pub color: ColorAdjust,
    #[serde(default)]
    pub lut: Option<Lut>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorLook {
    pub name: String,
    #[serde(default)]
    pub base: Option<LookBase>,
    #[serde(default)]
    pub steps: Vec<ColorStep>,
}

fn still(mask: &Mask) -> Mask {
    let fixed = |place: &Animated| Animated::Fixed(place.sample(TimeCode::ZERO));
    Mask {
        x: fixed(&mask.x),
        y: fixed(&mask.y),
        width: fixed(&mask.width),
        height: fixed(&mask.height),
        ..*mask
    }
}

fn mixed(color: &ColorAdjust, share: f32, kept: &ColorAdjust) -> ColorAdjust {
    let part = |value: f32, plain: f32| plain + (value - plain) * share;
    let small = |value: f32| value * share;
    ColorAdjust {
        exposure: small(color.exposure),
        contrast: part(color.contrast, 1.0),
        saturation: part(color.saturation, 1.0),
        temperature: small(color.temperature),
        shadows: small(color.shadows),
        highlights: small(color.highlights),
        vignette: small(color.vignette),
        shadow_tint: color.shadow_tint.map(small),
        midtone_tint: color.midtone_tint.map(small),
        highlight_tint: color.highlight_tint.map(small),
        curve: color.curve.map(small),
        pixelate: kept.pixelate,
        key: kept.key,
        key_strength: kept.key_strength,
    }
}

impl ColorLook {
    pub fn of(name: &str, clip: &Clip) -> Option<Self> {
        let plain = ColorAdjust::default();
        let color = ColorAdjust {
            pixelate: plain.pixelate,
            key: KeyScreen::None,
            key_strength: plain.key_strength,
            ..clip.color
        };
        let base = (color != plain || clip.lut.is_some()).then(|| LookBase {
            color,
            lut: clip.lut.clone(),
        });
        let steps: Vec<_> = clip
            .color_steps
            .iter()
            .map(|step| ColorStep {
                look: String::new(),
                mask: step.mask.as_ref().map(still),
                ..step.clone()
            })
            .collect();
        (base.is_some() || !steps.is_empty()).then(|| Self {
            name: name.into(),
            base,
            steps,
        })
    }

    pub fn on(&self, clip: &Clip, share: f32) -> (LookBase, Vec<ColorStep>) {
        let base = match &self.base {
            Some(base) => LookBase {
                color: mixed(&base.color, share, &clip.color),
                lut: base.lut.clone().map(|lut| Lut {
                    strength: lut.strength * share,
                    ..lut
                }),
            },
            None => LookBase {
                color: clip.color,
                lut: clip.lut.clone(),
            },
        };
        let own = clip.color_steps.iter();
        let own = own.filter(|step| step.look.is_empty()).cloned();
        let added = self.steps.iter().map(|step| ColorStep {
            id: ColorStepId::generate(),
            look: self.name.clone(),
            strength: step.strength * share,
            ..step.clone()
        });
        (base, own.chain(added).collect())
    }
}

fn ready(spanish: &str, english: &str, steps: Vec<ColorStep>) -> (String, ColorLook) {
    let look = ColorLook {
        name: spanish.into(),
        base: None,
        steps,
    };
    (english.into(), look)
}

pub fn ready_looks() -> Vec<(String, ColorLook)> {
    let plain = ColorStep::default;
    let only = |tone: Tone, step: ColorStep| ColorStep {
        tone: Some(tone),
        ..step
    };
    vec![
        ready(
            "Cálido natural",
            "Natural warm",
            vec![ColorStep {
                temperature: 0.06,
                contrast: 1.06,
                highlights: -0.15,
                shadow_tint: [0.012, 0.0, -0.012],
                ..plain()
            }],
        ),
        ready(
            "Cine azul y naranja",
            "Teal and orange",
            vec![
                ColorStep {
                    contrast: 1.12,
                    shadow_tint: [-0.05, 0.005, 0.045],
                    highlight_tint: [0.045, 0.005, -0.05],
                    ..plain()
                },
                only(
                    Tone::SKIN,
                    ColorStep {
                        saturation: 1.12,
                        ..plain()
                    },
                ),
            ],
        ),
        ready(
            "Película descolorida",
            "Faded film",
            vec![ColorStep {
                saturation: 0.78,
                curves: ColorCurves {
                    light: vec![[0.0, 0.08], [0.25, 0.27], [0.75, 0.76], [1.0, 0.94]],
                    ..ColorCurves::default()
                },
                highlight_tint: [0.02, 0.008, -0.028],
                ..plain()
            }],
        ),
        ready(
            "Blanco y negro intenso",
            "Strong black and white",
            vec![ColorStep {
                saturation: 0.0,
                curves: ColorCurves {
                    light: vec![[0.0, 0.0], [0.25, 0.18], [0.75, 0.83], [1.0, 1.0]],
                    ..ColorCurves::default()
                },
                ..plain()
            }],
        ),
        ready(
            "Noche fría",
            "Cold night",
            vec![ColorStep {
                exposure: -1.1,
                saturation: 0.6,
                temperature: -0.18,
                highlights: -0.5,
                shadow_tint: [-0.02, -0.005, 0.03],
                ..plain()
            }],
        ),
        ready(
            "Colores vivos",
            "Vivid colors",
            vec![ColorStep {
                contrast: 1.08,
                curves: ColorCurves {
                    saturation_saturation: vec![[0.0, 0.0], [0.3, 0.4], [1.0, 0.05]],
                    ..ColorCurves::default()
                },
                ..plain()
            }],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::are_valid_steps;
    use crate::ids::ClipId;
    use crate::timeline::Content;

    fn clip() -> Clip {
        Clip::new(
            ClipId::generate(),
            TimeCode::ZERO,
            TimeCode::from_millis(1000),
            Content::Adjustment,
        )
    }

    #[test]
    fn every_ready_look_is_valid_and_changes_the_picture() {
        for (english, look) in ready_looks() {
            assert!(!english.is_empty() && are_valid_steps(&look.steps));
            assert!(
                look.steps.iter().all(|step| !step.is_neutral()),
                "{english}"
            );
        }
    }

    #[test]
    fn a_look_replaces_the_last_look_and_keeps_the_own_steps() {
        let mut clip = clip();
        assert_eq!(ColorLook::of("Nada", &clip), None);
        clip.color_steps = vec![ColorStep::named("Mío")];
        let looks = ready_looks();
        for (_, look) in &looks[..2] {
            clip.color_steps = look.on(&clip, 0.5).1;
        }
        let names: Vec<_> = clip.color_steps.iter().map(|step| &*step.look).collect();
        let second = &*looks[1].1.name;
        assert_eq!(names, ["", second, second]);
        assert!((clip.color_steps[1].strength - 0.5).abs() < 1e-6);
        assert!(are_valid_steps(&clip.color_steps));
    }

    #[test]
    fn a_saved_look_takes_the_sliders_but_not_the_chroma_key() {
        let mut from = clip();
        from.color.exposure = 1.0;
        from.color.contrast = 1.4;
        from.color.key = KeyScreen::Blue;
        let look = ColorLook::of("Mío", &from).unwrap();
        let mut to = clip();
        to.color.key = KeyScreen::Green;
        to.color.pixelate = 0.2;
        let (base, steps) = look.on(&to, 0.5);
        assert_eq!(steps, []);
        assert!((base.color.exposure - 0.5).abs() < 1e-6);
        assert!((base.color.contrast - 1.2).abs() < 1e-6);
        assert_eq!(
            (base.color.key, base.color.pixelate),
            (KeyScreen::Green, 0.2)
        );
    }
}
