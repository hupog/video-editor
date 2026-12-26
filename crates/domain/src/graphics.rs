use crate::animated::{Animated, Easing, Keyframe};
use crate::time::TimeCode;
use crate::timeline::TextStyle;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

const LONGEST_MOTION: TimeCode = TimeCode::from_millis(10_000);
const LARGEST_COUNT: i32 = 1_000_000;
const SMALL: f32 = 0.5;
const OVERSHOOT: f32 = 1.12;
pub const COUNT_PLACE: &str = "{}";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextShadow {
    pub color: [u8; 3],
    pub opacity: f32,
    pub distance: f32,
    pub blur: f32,
    pub angle: f32,
}

impl TextShadow {
    pub(crate) fn is_valid(&self) -> bool {
        (0.0..=1.0).contains(&self.opacity)
            && (0.0..=1.0).contains(&self.distance)
            && (0.0..=1.0).contains(&self.blur)
            && (-180.0..=180.0).contains(&self.angle)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextBox {
    pub color: [u8; 3],
    pub opacity: f32,
    pub padding: f32,
    pub roundness: f32,
}

impl TextBox {
    pub(crate) fn is_valid(&self) -> bool {
        (0.0..=1.0).contains(&self.opacity)
            && (0.0..=2.0).contains(&self.padding)
            && (0.0..=1.0).contains(&self.roundness)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MotionKind {
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Typewriter,
    WordByWord,
    Pop,
    Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Motion {
    pub kind: MotionKind,
    pub duration: TimeCode,
}

impl Motion {
    fn is_valid(&self) -> bool {
        self.duration > TimeCode::ZERO && self.duration <= LONGEST_MOTION
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Count {
    pub from: i32,
    pub to: i32,
    #[serde(default)]
    pub clock: bool,
}

impl Count {
    fn is_valid(&self) -> bool {
        let limits = -LARGEST_COUNT..=LARGEST_COUNT;
        limits.contains(&self.from) && limits.contains(&self.to)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "counts are limited to one million"
    )]
    fn at(self, progress: f32) -> i32 {
        let steps = self.to - self.from;
        let shown = (progress * (steps.abs() + 1) as f32) as i32;
        self.from + shown.min(steps.abs()) * steps.signum()
    }

    pub fn written(self, text: &str, progress: f32) -> String {
        let value = self.at(progress);
        let number = if self.clock {
            let sign = if value < 0 { "-" } else { "" };
            let (minutes, seconds) = (value.abs() / 60, value.abs() % 60);
            format!("{sign}{minutes}:{seconds:02}")
        } else {
            value.to_string()
        };
        if text.contains(COUNT_PLACE) {
            text.replace(COUNT_PLACE, &number)
        } else {
            format!("{text} {number}").trim().into()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Run {
    pub from: f32,
    pub to: f32,
}

impl Default for Run {
    fn default() -> Self {
        Self { from: 0.0, to: 1.0 }
    }
}

impl Run {
    fn is_valid(&self) -> bool {
        self.from >= 0.0 && self.from <= self.to && self.to <= 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reveal {
    Everything,
    Letters(f32),
    Words(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub opacity: f32,
    pub reveal: Reveal,
}

impl Pose {
    pub const STILL: Self = Self {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        opacity: 1.0,
        reveal: Reveal::Everything,
    };
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a moment inside a clip needs no more than f32 precision"
)]
fn share(part: TimeCode, whole: TimeCode) -> f32 {
    if whole <= TimeCode::ZERO {
        return 1.0;
    }
    (part.as_seconds() / whole.as_seconds()).clamp(0.0, 1.0) as f32
}

fn eased(values: &[(i64, f32)], progress: f32) -> f32 {
    let frames = values.iter().map(|(percent, value)| Keyframe {
        at: TimeCode::from_ticks(percent * 1000),
        value: *value,
        easing: Easing::Smooth,
    });
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the progress goes from zero to one"
    )]
    let at = TimeCode::from_ticks((progress * 100_000.0) as i64);
    Animated::Keyframes(frames.collect()).sample(at)
}

impl MotionKind {
    pub const ALL: [Self; 9] = [
        Self::Fade,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::Typewriter,
        Self::WordByWord,
        Self::Pop,
        Self::Zoom,
    ];

    fn pose(self, progress: f32, direction: f32) -> Pose {
        let away = eased(&[(0, direction), (100, 0.0)], progress);
        let still = Pose::STILL;
        match self {
            Self::Fade => Pose {
                opacity: progress,
                ..still
            },
            Self::SlideLeft => Pose { x: away, ..still },
            Self::SlideRight => Pose { x: -away, ..still },
            Self::SlideUp => Pose { y: away, ..still },
            Self::SlideDown => Pose { y: -away, ..still },
            Self::Typewriter => Pose {
                reveal: Reveal::Letters(progress),
                ..still
            },
            Self::WordByWord => Pose {
                reveal: Reveal::Words(progress),
                ..still
            },
            Self::Pop => Pose {
                scale: eased(&[(0, 0.0), (70, OVERSHOOT), (100, 1.0)], progress),
                ..still
            },
            Self::Zoom => Pose {
                scale: eased(&[(0, SMALL), (100, 1.0)], progress),
                opacity: progress,
                ..still
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Graphic {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design: Option<Box<TextStyle>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Motion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<Motion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<Count>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rolls: bool,
    pub run: Run,
}

impl Graphic {
    pub(crate) fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.design.as_ref().is_none_or(|design| design.is_valid())
            && self.entrance.iter().chain(&self.exit).all(Motion::is_valid)
            && self.count.as_ref().is_none_or(Count::is_valid)
            && self.run.is_valid()
    }

    pub fn progress(&self, elapsed: TimeCode, duration: TimeCode) -> f32 {
        self.run.from + (self.run.to - self.run.from) * share(elapsed, duration)
    }

    pub fn pose(&self, elapsed: TimeCode, duration: TimeCode) -> Pose {
        let longest = if self.entrance.is_some() && self.exit.is_some() {
            TimeCode::from_ticks(duration.ticks() / 2)
        } else {
            duration
        };
        if let Some(entrance) = self.entrance {
            let length = entrance.duration.min(longest);
            if elapsed < length {
                return entrance.kind.pose(share(elapsed, length), 1.0);
            }
        }
        if let Some(exit) = self.exit {
            let (length, left) = (exit.duration.min(longest), duration - elapsed);
            if left < length {
                return exit.kind.pose(share(left, length), -1.0);
            }
        }
        Pose::STILL
    }

    pub(crate) fn split(&mut self, part: TimeCode, whole: TimeCode) -> Self {
        let middle = self.progress(part, whole);
        let mut right = self.clone();
        self.exit = None;
        self.run.to = middle;
        right.entrance = None;
        right.run.from = middle;
        right
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    Ellipse,
    Line,
    Arrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShapeOutline {
    pub color: [u8; 3],
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Shape {
    pub kind: ShapeKind,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub roundness: f32,
    pub fill: Option<[u8; 3]>,
    #[serde(default)]
    pub outline: Option<ShapeOutline>,
    #[serde(default)]
    pub fills_up: bool,
}

impl Shape {
    pub const SIZES: RangeInclusive<f32> = 0.002..=8.0;
    pub const OUTLINES: RangeInclusive<f32> = 0.0..=0.5;

    pub(crate) fn is_valid(&self) -> bool {
        Self::SIZES.contains(&self.width)
            && Self::SIZES.contains(&self.height)
            && (0.0..=1.0).contains(&self.roundness)
            && self
                .outline
                .is_none_or(|outline| Self::OUTLINES.contains(&outline.width))
    }
}

#[cfg(test)]
mod tests;
