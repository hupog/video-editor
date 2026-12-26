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
        let eased = match from.easing {
            Easing::Linear => progress,
            Easing::Hold => 0.0,
            Easing::Smooth => progress * progress * (3.0 - 2.0 * progress),
        };
        from.value + (to.value - from.value) * eased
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
                    && frames.iter().all(|frame| frame.value.is_finite())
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
            let easing = before.map_or(Easing::Linear, |before| before.easing);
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
