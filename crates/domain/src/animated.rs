use crate::time::TimeCode;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    Hold,
    Smooth,
    EaseIn,
    EaseOut,
    Custom(Handles),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Handles {
    pub x1: i16,
    pub y1: i16,
    pub x2: i16,
    pub y2: i16,
}

impl Handles {
    pub(crate) const EASE_IN: Self = Self {
        x1: 42,
        y1: 0,
        x2: 100,
        y2: 100,
    };
    pub(crate) const EASE_OUT: Self = Self {
        x1: 0,
        y1: 0,
        x2: 58,
        y2: 100,
    };

    fn is_valid(self) -> bool {
        [self.x1, self.x2]
            .iter()
            .all(|place| (0..=100).contains(place))
            && [self.y1, self.y2]
                .iter()
                .all(|height| (-100..=200).contains(height))
    }

    fn ease(self, progress: f32) -> f32 {
        let along = |first: i16, second: i16, step: f32| {
            let (first, second) = (f32::from(first) / 100.0, f32::from(second) / 100.0);
            let rest = 1.0 - step;
            3.0 * rest * rest * step * first
                + 3.0 * rest * step * step * second
                + step * step * step
        };
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..20 {
            let middle = f32::midpoint(low, high);
            if along(self.x1, self.x2, middle) < progress {
                low = middle;
            } else {
                high = middle;
            }
        }
        along(self.y1, self.y2, f32::midpoint(low, high))
    }

    pub(crate) fn area(self, progress: f64) -> f64 {
        let point = |first: i16, second: i16, step: f64| {
            let (first, second) = (f64::from(first) / 100.0, f64::from(second) / 100.0);
            let rest = 1.0 - step;
            let speed = 3.0 * rest * rest * first
                + 6.0 * rest * step * (second - first)
                + 3.0 * step * step * (1.0 - second);
            let place = 3.0 * rest * step * (rest * first + step * second) + step.powi(3);
            (place, speed)
        };
        let (mut low, mut high) = (0.0_f64, 1.0_f64);
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            if point(self.x1, self.x2, middle).0 < progress {
                low = middle;
            } else {
                high = middle;
            }
        }
        let half = f64::midpoint(low, high) / 2.0;
        let sides = 0.6_f64.sqrt();
        [(-sides, 5.0), (0.0, 8.0), (sides, 5.0)]
            .map(|(place, weight)| {
                let step = half * (1.0 + place);
                let (height, _) = point(self.y1, self.y2, step);
                let (_, speed) = point(self.x1, self.x2, step);
                weight / 9.0 * height * speed * half
            })
            .iter()
            .sum()
    }

    pub(crate) fn stays_between_the_values(self) -> bool {
        self.is_valid()
            && [self.y1, self.y2]
                .iter()
                .all(|height| (0..=100).contains(height))
    }
}

impl Easing {
    pub fn ease(self, progress: f32) -> f32 {
        match self {
            Self::Linear => progress,
            Self::Hold => 0.0,
            Self::Smooth => progress * progress * (3.0 - 2.0 * progress),
            Self::EaseIn => Handles::EASE_IN.ease(progress),
            Self::EaseOut => Handles::EASE_OUT.ease(progress),
            Self::Custom(handles) => handles.ease(progress),
        }
    }

    #[must_use]
    pub const fn mirrored(self) -> Self {
        match self {
            Self::EaseIn => Self::EaseOut,
            Self::EaseOut => Self::EaseIn,
            Self::Custom(Handles { x1, y1, x2, y2 }) => Self::Custom(Handles {
                x1: 100 - x2,
                y1: 100 - y2,
                x2: 100 - x1,
                y2: 100 - y1,
            }),
            same => same,
        }
    }

    pub(crate) fn is_valid(self) -> bool {
        match self {
            Self::Custom(handles) => handles.is_valid(),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Keyframe {
    pub at: TimeCode,
    pub value: f32,
    #[serde(default)]
    pub easing: Easing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Animated {
    Fixed(f32),
    Keyframes(Vec<Keyframe>),
}

impl Animated {
    pub fn sample(&self, at: TimeCode) -> f32 {
        let frames = match self {
            Self::Fixed(value) => return *value,
            Self::Keyframes(frames) => frames,
        };
        let next = frames.partition_point(|frame| frame.at <= at);
        let Some(from) = next.checked_sub(1).and_then(|index| frames.get(index)) else {
            return frames.first().map_or(0.0, |frame| frame.value);
        };
        let Some(to) = frames.get(next) else {
            return from.value;
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "interpolation needs no more than f32 precision"
        )]
        let progress = ((at - from.at).as_seconds() / (to.at - from.at).as_seconds()) as f32;
        from.value + (to.value - from.value) * from.easing.ease(progress)
    }

    #[must_use]
    pub fn with_keyframe(&self, keyframe: Keyframe) -> Self {
        let mut frames = match self {
            Self::Fixed(_) => Vec::new(),
            Self::Keyframes(frames) => frames.clone(),
        };
        frames.retain(|frame| frame.at != keyframe.at);
        let index = frames.partition_point(|frame| frame.at < keyframe.at);
        frames.insert(index, keyframe);
        Self::Keyframes(frames)
    }

    #[must_use]
    pub fn without_keyframe(&self, at: TimeCode) -> Self {
        let Self::Keyframes(frames) = self else {
            return self.clone();
        };
        let kept: Vec<_> = frames
            .iter()
            .copied()
            .filter(|frame| frame.at != at)
            .collect();
        if kept.is_empty() {
            Self::Fixed(self.sample(at))
        } else {
            Self::Keyframes(kept)
        }
    }

    pub fn is_valid(&self) -> bool {
        match self {
            Self::Fixed(value) => value.is_finite(),
            Self::Keyframes(frames) => {
                !frames.is_empty()
                    && frames
                        .iter()
                        .all(|frame| frame.value.is_finite() && frame.easing.is_valid())
                    && frames.windows(2).all(|pair| pair[0].at < pair[1].at)
            }
        }
    }

    pub(crate) fn stays_within(&self, range: &RangeInclusive<f32>) -> bool {
        self.is_valid()
            && match self {
                Self::Fixed(value) => range.contains(value),
                Self::Keyframes(frames) => frames.iter().all(|frame| range.contains(&frame.value)),
            }
    }

    pub(crate) fn rescale(&mut self, new: TimeCode, old: TimeCode) {
        if let Self::Keyframes(frames) = self {
            for frame in frames.iter_mut() {
                frame.at = frame.at.scaled(new.ticks(), old.ticks());
            }
            frames.dedup_by_key(|frame| frame.at);
        }
    }

    pub(crate) fn map_times(&mut self, moved: impl Fn(TimeCode) -> TimeCode) {
        if let Self::Keyframes(frames) = self {
            for frame in frames.iter_mut() {
                frame.at = moved(frame.at);
            }
            frames.dedup_by_key(|frame| frame.at);
        }
    }

    pub(crate) fn mirrored(&self, length: TimeCode) -> Self {
        let Self::Keyframes(frames) = self else {
            return self.clone();
        };
        let instant = TimeCode::from_ticks(1);
        let mut turned: Vec<Keyframe> = Vec::with_capacity(frames.len());
        for (index, frame) in frames.iter().enumerate().rev() {
            let before = index.checked_sub(1).and_then(|index| frames.get(index));
            let easing = before.map_or(Easing::Linear, |before| before.easing.mirrored());
            let at = length - frame.at;
            if let Some(held) = before.filter(|before| before.easing == Easing::Hold) {
                turned.push(Keyframe {
                    at: at - instant,
                    easing: Easing::Hold,
                    ..*frame
                });
                turned.push(Keyframe {
                    at,
                    value: held.value,
                    easing,
                });
            } else {
                turned.push(Keyframe {
                    at,
                    easing,
                    ..*frame
                });
            }
        }
        turned.dedup_by_key(|frame| frame.at);
        Self::Keyframes(turned)
    }

    pub(crate) fn shift(&mut self, delta: TimeCode) {
        if let Self::Keyframes(frames) = self {
            for frame in frames {
                frame.at += delta;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(easing: Easing) -> Animated {
        let frame = |millis, value| Keyframe {
            at: TimeCode::from_millis(millis),
            value,
            easing,
        };
        Animated::Keyframes(vec![frame(1000, 0.0), frame(2000, 10.0)])
    }

    #[test]
    fn interpolates_between_keyframes_and_holds_outside() {
        let at = |millis| ramp(Easing::Linear).sample(TimeCode::from_millis(millis));
        assert!((at(1500) - 5.0).abs() < 1e-4);
        assert!((at(0) - 0.0).abs() < 1e-4);
        assert!((at(9000) - 10.0).abs() < 1e-4);
    }

    #[test]
    fn hold_keeps_the_value_until_the_next_keyframe() {
        let value = ramp(Easing::Hold).sample(TimeCode::from_millis(1999));
        assert!(value.abs() < 1e-4);
    }

    #[test]
    fn eased_curves_start_and_end_on_the_values_and_mirror_each_other() {
        let at = |easing, millis| ramp(easing).sample(TimeCode::from_millis(millis));
        let back = Easing::Custom(Handles {
            x1: 30,
            y1: -60,
            x2: 70,
            y2: 160,
        });
        for easing in [Easing::EaseIn, Easing::EaseOut, back] {
            assert!(at(easing, 1000).abs() < 1e-3 && (at(easing, 2000) - 10.0).abs() < 1e-3);
            for step in [0.1, 0.35, 0.8] {
                let mirrored = 1.0 - easing.mirrored().ease(1.0 - step);
                assert!((easing.ease(step) - mirrored).abs() < 1e-3);
            }
        }
        assert!(at(Easing::EaseIn, 1300) < 2.5 && at(Easing::EaseOut, 1300) > 3.5);
        assert!(at(back, 1150) < 0.0 && at(back, 1850) > 10.0);
        let smooth = Easing::Custom(Handles {
            x1: 33,
            y1: 0,
            x2: 67,
            y2: 100,
        });
        assert!((at(smooth, 1300) - at(Easing::Smooth, 1300)).abs() < 0.05);
    }

    #[test]
    fn a_handle_outside_the_time_between_keyframes_is_invalid() {
        let with = |x1| {
            ramp(Easing::Custom(Handles {
                x1,
                y1: 0,
                x2: 50,
                y2: 100,
            }))
        };
        assert!(with(0).is_valid() && !with(-1).is_valid() && !with(101).is_valid());
    }

    #[test]
    fn keyframes_are_kept_in_order_and_the_last_one_leaves_its_value() {
        let keyframe = |millis, value| Keyframe {
            at: TimeCode::from_millis(millis),
            value,
            easing: Easing::Smooth,
        };
        let animated = Animated::Fixed(1.0)
            .with_keyframe(keyframe(2000, 5.0))
            .with_keyframe(keyframe(1000, 2.0))
            .with_keyframe(keyframe(2000, 6.0));
        assert_eq!(
            animated,
            Animated::Keyframes(vec![keyframe(1000, 2.0), keyframe(2000, 6.0)])
        );
        let single = animated.without_keyframe(TimeCode::from_millis(1000));
        assert_eq!(
            single.without_keyframe(TimeCode::from_millis(2000)),
            Animated::Fixed(6.0)
        );
    }

    #[test]
    fn unordered_or_empty_keyframes_are_invalid() {
        assert!(!Animated::Keyframes(vec![]).is_valid());
        assert!(!Animated::Fixed(f32::NAN).is_valid());
        let Animated::Keyframes(mut frames) = ramp(Easing::Linear) else {
            unreachable!()
        };
        frames.reverse();
        assert!(!Animated::Keyframes(frames).is_valid());
    }
}
