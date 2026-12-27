use super::{ColorCurves, ColorStep};
use crate::ports::Thumbnail;

const SAMPLES: usize = 20_000;
const SHARES: [f32; 5] = [0.02, 0.25, 0.5, 0.75, 0.98];
const NARROW: f32 = 0.02;
const STEEPEST: f32 = 4.0;
const GRAY: f32 = 0.35;
const REACH: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorMeasure(Vec<[f32; 3]>);

fn shown(pixel: &[u8]) -> [f32; 3] {
    [0, 1, 2].map(|channel| f32::from(pixel[channel]) / 255.0)
}

fn linear(signal: f32) -> f32 {
    if signal <= 0.040_45 {
        signal / 12.92
    } else {
        ((signal + 0.055) / 1.055).powf(2.4)
    }
}

fn signal(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

fn light([red, green, blue]: [f32; 3]) -> f32 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn span(color: [f32; 3]) -> f32 {
    let most = color.into_iter().fold(0.0, f32::max);
    most - color.into_iter().fold(1.0, f32::min)
}

#[expect(clippy::cast_precision_loss, reason = "there are few samples")]
fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (total, count) = values.fold((0.0, 0_usize), |(total, count), value| {
        (total + value, count + 1)
    });
    total / count.max(1) as f32
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a share of a short list is a place in it"
)]
fn at(sorted: &[f32], share: f32) -> f32 {
    let place = (sorted.len().saturating_sub(1) as f32 * share).round() as usize;
    sorted.get(place).copied().unwrap_or(0.0)
}

fn sorted(values: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut values: Vec<_> = values.collect();
    values.sort_by(f32::total_cmp);
    values
}

fn rounded(value: f32) -> f32 {
    (value * 1000.0).round() / 1000.0
}

impl ColorMeasure {
    pub fn of(pictures: &[Thumbnail]) -> Self {
        let every = pictures.iter().flat_map(|own| own.rgba.as_chunks::<4>().0);
        let count: usize = pictures.iter().map(|own| own.rgba.len() / 4).sum();
        let step = (count / SAMPLES).max(1) | 1;
        Self(every.step_by(step).map(|pixel| shown(pixel)).collect())
    }

    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the place is kept inside the picture"
    )]
    pub fn color_at(picture: &Thumbnail, [x, y]: [f32; 2]) -> [f32; 3] {
        let place = |share: f32, side: u32| {
            let last = side.saturating_sub(1);
            let middle = (share.clamp(0.0, 1.0) * last as f32) as u32;
            middle.saturating_sub(REACH)..=(middle + REACH).min(last)
        };
        let near = place(y, picture.height).flat_map(|row| {
            place(x, picture.width).filter_map(move |column| {
                let start = (row * picture.width + column) as usize * 4;
                picture.rgba.get(start..start + 4).map(shown)
            })
        });
        let near: Vec<_> = near.collect();
        [0, 1, 2].map(|channel| mean(near.iter().map(|color| color[channel])))
    }

    pub fn distance(&self, other: &Self) -> f32 {
        let parts = [0, 1, 2].into_iter().flat_map(|channel| {
            let (own, wanted) = (self.channel(channel), other.channel(channel));
            SHARES.map(|share| (at(&own, share) - at(&wanted, share)).abs())
        });
        mean(parts)
    }

    fn channel(&self, channel: usize) -> Vec<f32> {
        sorted(self.0.iter().map(|color| color[channel]))
    }

    #[must_use]
    pub fn balanced(&self) -> ColorStep {
        let seen = |color: &&[f32; 3]| {
            let bright = light(**color);
            (0.05..=0.97).contains(&bright)
        };
        let is_gray = |color: &&[f32; 3]| {
            let most = color.iter().copied().fold(0.0, f32::max);
            span(**color) <= most * GRAY
        };
        let usable: Vec<_> = self.0.iter().filter(seen).collect();
        let grays: Vec<_> = usable.iter().copied().filter(is_gray).collect();
        let is_enough = grays.len() * 10 >= usable.len();
        let (chosen, trust) = if is_enough {
            (grays, 1.0)
        } else {
            (usable, 0.4)
        };
        if chosen.is_empty() {
            return ColorStep::named(ColorStep::BALANCE);
        }
        let [red, green, blue] =
            [0, 1, 2].map(|channel| mean(chosen.iter().map(|color| linear(color[channel]))));
        let temperature = ((blue - red) / (blue + red).max(1e-4) * trust).clamp(-0.4, 0.4);
        let tint = ((1.0 - red * (1.0 + temperature) / green.max(1e-4)) * trust).clamp(-0.3, 0.3);
        let whiter = [1.0 + temperature, 1.0 - tint, 1.0 - temperature];
        let lights = sorted(self.0.iter().map(|color| {
            let parts = [0, 1, 2].map(|channel| linear(color[channel]) * whiter[channel]);
            light(parts)
        }));
        let (middle, top) = (at(&lights, 0.5).max(0.002), at(&lights, 0.98).max(0.01));
        let wanted = ((0.18 / middle).log2() * 0.7).clamp(-1.5, 2.0);
        let exposure = wanted.min((1.0 / top).log2().max(0.0) + 0.25);
        let gain = exposure.exp2();
        let spread = signal((at(&lights, 0.95) * gain).min(1.0)) - signal(at(&lights, 0.05) * gain);
        ColorStep {
            exposure: rounded(exposure),
            temperature: rounded(temperature),
            tint: rounded(tint),
            contrast: rounded((0.7 / spread.max(0.1)).clamp(0.95, 1.2)),
            ..ColorStep::named(ColorStep::BALANCE)
        }
    }

    #[must_use]
    pub fn matching(&self, wanted: &Self) -> ColorStep {
        let mut step = ColorStep::named(ColorStep::MATCH);
        if self.0.is_empty() || wanted.0.is_empty() {
            return step;
        }
        let [red, green, blue] =
            [0, 1, 2].map(|channel| line(&self.channel(channel), &wanted.channel(channel)));
        let moved = self.0.iter().map(|color| {
            [
                ColorCurves::level(&red, color[0]),
                ColorCurves::level(&green, color[1]),
                ColorCurves::level(&blue, color[2]),
            ]
        });
        let (own, other) = (
            mean(moved.map(span)),
            mean(wanted.0.iter().map(|color| span(*color))),
        );
        if own > 0.01 {
            step.saturation = rounded((other / own).clamp(0.5, 1.6));
        }
        step.curves = ColorCurves {
            red,
            green,
            blue,
            ..ColorCurves::default()
        };
        step
    }
}

fn line(from: &[f32], to: &[f32]) -> Vec<[f32; 2]> {
    let mut points: Vec<[f32; 2]> = Vec::new();
    for share in SHARES {
        let (x, y) = (at(from, share), at(to, share));
        let Some([before, level]) = points.last().copied() else {
            points.push([x, y]);
            continue;
        };
        if x - before >= NARROW {
            points.push([x, y.min(level + (x - before) * STEEPEST)]);
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(color: impl Fn(u8) -> [f32; 3]) -> Thumbnail {
        let bytes = |value: f32| {
            let value = (value.clamp(0.0, 1.0) * 255.0).round();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the value fits a byte"
            )]
            let value = value as u8;
            value
        };
        let pixels = (0..=255_u8).flat_map(|level| {
            let [red, green, blue] = color(level).map(bytes);
            [red, green, blue, 255]
        });
        Thumbnail {
            width: 16,
            height: 16,
            rgba: pixels.collect(),
        }
    }

    fn cast(level: u8) -> [f32; 3] {
        let value = linear(f32::from(level) / 255.0 * 0.6);
        [signal(value * 1.3), signal(value), signal(value * 0.7)]
    }

    #[test]
    fn a_warm_dark_picture_is_cooled_and_lightened() {
        let step = ColorMeasure::of(&[picture(cast)]).balanced();
        assert!(step.temperature < -0.2, "{step:?}");
        assert!(step.exposure > 0.2 && step.exposure <= 2.0, "{step:?}");
        let gray = |level: u8| [f32::from(level) / 255.0; 3];
        let step = ColorMeasure::of(&[picture(gray)]).balanced();
        assert!(step.temperature.abs() < 0.01 && step.tint.abs() < 0.01);
        assert!(step.exposure.abs() < 0.3, "{step:?}");
        assert!(ColorMeasure::default().balanced().is_neutral());
    }

    #[test]
    fn matching_moves_every_channel_to_the_other_picture() {
        let other = |level: u8| {
            let level = f32::from(level) / 255.0;
            [0.1 + level * 0.6, 0.1 + level * 0.7, 0.2 + level * 0.8]
        };
        let own = ColorMeasure::of(&[picture(cast)]);
        let wanted = ColorMeasure::of(&[picture(other)]);
        let step = own.matching(&wanted);
        assert!(step.is_valid());
        for share in [0.1, 0.4, 0.6, 0.9] {
            for (channel, curve) in step.curves.tones()[..3].iter().enumerate() {
                let level = ColorCurves::level(curve, at(&own.channel(channel), share));
                let goal = at(&wanted.channel(channel), share);
                assert!(
                    (level - goal).abs() < 0.03,
                    "{share} {channel}: {level} {goal}"
                );
            }
        }
    }

    #[test]
    fn a_plain_picture_can_be_matched_and_picked() {
        let plain = |color: [f32; 3]| picture(move |_| color);
        let step = ColorMeasure::of(&[plain([0.5; 3])])
            .matching(&ColorMeasure::of(&[plain([0.6, 0.4, 0.2])]));
        assert!(step.is_valid());
        assert!((ColorCurves::level(&step.curves.blue, 0.5) - 0.2).abs() < 0.01);
        let red = ColorMeasure::color_at(&plain([1.0, 0.0, 0.0]), [1.0, 1.0]);
        assert!((red[0] - 1.0).abs() < 1e-6 && red[1].abs() < 1e-6);
    }
}
