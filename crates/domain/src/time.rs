use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Neg, Sub};
use thiserror::Error;

pub const TICKS_PER_SECOND: i64 = 705_600_000;
const TICKS_PER_MILLISECOND: i64 = TICKS_PER_SECOND / 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum TimeError {
    #[error("a range must end after it starts")]
    EmptyRange,
    #[error("a ratio cannot contain zero")]
    ZeroRatio,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct TimeCode(i64);

impl TimeCode {
    pub const ZERO: Self = Self(0);

    pub const fn from_ticks(ticks: i64) -> Self {
        Self(ticks)
    }

    pub const fn from_millis(millis: i64) -> Self {
        Self(millis.saturating_mul(TICKS_PER_MILLISECOND))
    }

    pub const fn ticks(self) -> i64 {
        self.0
    }

    pub const fn as_millis(self) -> i64 {
        self.0 / TICKS_PER_MILLISECOND
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "seconds are only used for display and rendering"
    )]
    pub fn as_seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    #[must_use]
    pub fn scaled(self, numerator: i64, denominator: i64) -> Self {
        let wide = i128::from(self.0) * i128::from(numerator);
        let half = i128::from(denominator) / 2;
        let rounded = (wide + half).div_euclid(i128::from(denominator));
        Self(i64::try_from(rounded).unwrap_or(if rounded < 0 { i64::MIN } else { i64::MAX }))
    }
}

impl Add for TimeCode {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl AddAssign for TimeCode {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for TimeCode {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

impl Neg for TimeCode {
    type Output = Self;

    fn neg(self) -> Self {
        Self(self.0.saturating_neg())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RawRange")]
pub struct TimeRange {
    start: TimeCode,
    end: TimeCode,
}

#[derive(Deserialize, JsonSchema)]
struct RawRange {
    start: TimeCode,
    end: TimeCode,
}

impl TryFrom<RawRange> for TimeRange {
    type Error = TimeError;

    fn try_from(raw: RawRange) -> Result<Self, TimeError> {
        Self::new(raw.start, raw.end)
    }
}

impl TimeRange {
    pub fn new(start: TimeCode, end: TimeCode) -> Result<Self, TimeError> {
        if end <= start {
            return Err(TimeError::EmptyRange);
        }
        Ok(Self { start, end })
    }

    pub const fn start(&self) -> TimeCode {
        self.start
    }

    pub const fn end(&self) -> TimeCode {
        self.end
    }

    pub fn duration(&self) -> TimeCode {
        self.end - self.start
    }

    pub fn contains(&self, at: TimeCode) -> bool {
        self.start <= at && at < self.end
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

#[derive(Deserialize, JsonSchema)]
struct RawRatio {
    num: u32,
    den: u32,
}

macro_rules! ratio {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
        #[serde(try_from = "RawRatio")]
        pub struct $name {
            num: u32,
            den: u32,
        }

        impl TryFrom<RawRatio> for $name {
            type Error = TimeError;

            fn try_from(raw: RawRatio) -> Result<Self, TimeError> {
                Self::new(raw.num, raw.den)
            }
        }

        impl $name {
            pub const fn new(num: u32, den: u32) -> Result<Self, TimeError> {
                if num == 0 || den == 0 {
                    return Err(TimeError::ZeroRatio);
                }
                Ok(Self { num, den })
            }

            pub const fn num(&self) -> u32 {
                self.num
            }

            pub const fn den(&self) -> u32 {
                self.den
            }
        }
    };
}

ratio!(FrameRate);
ratio!(Speed);

impl FrameRate {
    pub const FPS_30: Self = Self { num: 30, den: 1 };

    pub fn time_of_frame(&self, frame: i64) -> TimeCode {
        TimeCode(frame).scaled(TICKS_PER_SECOND * i64::from(self.den), i64::from(self.num))
    }

    pub fn nearest_frame(&self, time: TimeCode) -> i64 {
        time.scaled(i64::from(self.num), TICKS_PER_SECOND * i64::from(self.den))
            .0
    }

    pub fn snap(&self, time: TimeCode) -> TimeCode {
        self.time_of_frame(self.nearest_frame(time))
    }

    pub fn frame_start(&self, time: TimeCode) -> TimeCode {
        let nearest = self.nearest_frame(time);
        let start = self.time_of_frame(nearest);
        if start > time {
            self.time_of_frame(nearest - 1)
        } else {
            start
        }
    }

    pub fn frame_duration(&self) -> TimeCode {
        self.time_of_frame(1)
    }
}

impl Speed {
    pub const NORMAL: Self = Self { num: 1, den: 1 };
    const MOST_TIMES: u64 = 1000;

    pub(crate) fn is_valid(self) -> bool {
        let (num, den) = (u64::from(self.num), u64::from(self.den));
        num <= den * Self::MOST_TIMES && den <= num * Self::MOST_TIMES
    }

    pub fn source_to_timeline(&self, duration: TimeCode) -> TimeCode {
        duration.scaled(i64::from(self.den), i64::from(self.num))
    }

    pub fn timeline_to_source(&self, duration: TimeCode) -> TimeCode {
        duration.scaled(i64::from(self.num), i64::from(self.den))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_frame_rates_are_exact() {
        for (num, den) in [(24_000, 1001), (30_000, 1001), (60_000, 1001), (25, 1)] {
            let rate = FrameRate::new(num, den).unwrap();
            let whole = i64::from(den) * TICKS_PER_SECOND;
            assert_eq!(rate.time_of_frame(i64::from(num)).ticks(), whole);
            assert_eq!(whole % i64::from(num), 0);
        }
    }

    #[test]
    fn snapping_picks_the_nearest_frame() {
        let rate = FrameRate::FPS_30;
        assert_eq!(rate.nearest_frame(TimeCode::from_millis(49)), 1);
        assert_eq!(rate.nearest_frame(TimeCode::from_millis(51)), 2);
        assert_eq!(rate.nearest_frame(TimeCode::from_millis(-49)), -1);
        let third = rate.time_of_frame(3);
        assert_eq!(rate.frame_start(TimeCode::from_millis(133)), third);
        assert_eq!(rate.frame_start(third), third);
    }

    #[test]
    fn double_speed_halves_the_timeline_duration() {
        let speed = Speed::new(2, 1).unwrap();
        let source = TimeCode::from_millis(3000);
        assert_eq!(
            speed.source_to_timeline(source),
            TimeCode::from_millis(1500)
        );
    }

    #[test]
    fn deserializing_rejects_an_inverted_range() {
        assert!(serde_json::from_str::<TimeRange>(r#"{"start":10,"end":5}"#).is_err());
        assert!(serde_json::from_str::<FrameRate>(r#"{"num":30,"den":0}"#).is_err());
    }
}
