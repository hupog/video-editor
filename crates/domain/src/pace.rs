use crate::animated::{Animated, Easing, Handles, Keyframe};
use crate::time::{Speed, TICKS_PER_SECOND, TimeCode, TimeRange};
use crate::timeline::{Clip, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

const RATES: RangeInclusive<f32> = 0.1..=10.0;
const INSTANT: TimeCode = TimeCode::from_ticks(1);
const LONGEST: TimeCode = TimeCode::from_ticks(24 * 3600 * TICKS_PER_SECOND);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Forward,
    Backward,
    Still,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Pace {
    pub direction: Direction,
    pub ramp: Option<Animated>,
    pub keep_pitch: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatePoint {
    pub at: TimeCode,
    pub rate: f32,
    pub easing: Easing,
}

impl Pace {
    pub fn is_steady(&self) -> bool {
        self.direction == Direction::Forward && self.ramp.is_none()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.ramp.as_ref().is_none_or(|ramp| {
            ramp.stays_within(&RATES) && points(ramp).iter().all(|point| fits_a_ramp(point.easing))
        })
    }

    pub(crate) fn shift(&mut self, delta: TimeCode) {
        if let Some(ramp) = &mut self.ramp {
            ramp.shift(delta);
        }
    }
}

fn fits_a_ramp(easing: Easing) -> bool {
    match easing {
        Easing::Custom(handles) => handles.stays_between_the_values(),
        _ => true,
    }
}

fn area(easing: Easing, progress: f64) -> f64 {
    let square = progress * progress;
    match easing {
        Easing::Linear => square / 2.0,
        Easing::Hold => 0.0,
        Easing::Smooth => square * progress - square * square / 2.0,
        Easing::EaseIn => Handles::EASE_IN.area(progress),
        Easing::EaseOut => Handles::EASE_OUT.area(progress),
        Easing::Custom(handles) => handles.area(progress),
    }
}

fn points(ramp: &Animated) -> Vec<RatePoint> {
    match ramp {
        Animated::Fixed(rate) => vec![RatePoint {
            at: TimeCode::ZERO,
            rate: *rate,
            easing: Easing::Linear,
        }],
        Animated::Keyframes(frames) => frames
            .iter()
            .map(|frame| RatePoint {
                at: frame.at,
                rate: frame.value,
                easing: frame.easing,
            })
            .collect(),
    }
}

fn part_of_segment(from: RatePoint, to: RatePoint, until: TimeCode) -> f64 {
    let length = (to.at - from.at).as_seconds();
    if until <= from.at || length <= 0.0 {
        return 0.0;
    }
    let elapsed = (until.min(to.at) - from.at).as_seconds();
    let eased = area(from.easing, elapsed / length);
    f64::from(from.rate) * elapsed + f64::from(to.rate - from.rate) * length * eased
}

fn played_since_first(points: &[RatePoint], until: TimeCode) -> f64 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return until.as_seconds();
    };
    let before = (until - first.at).min(TimeCode::ZERO).as_seconds() * f64::from(first.rate);
    let after = (until - last.at).max(TimeCode::ZERO).as_seconds() * f64::from(last.rate);
    let inside: f64 = points
        .windows(2)
        .map(|pair| part_of_segment(pair[0], pair[1], until))
        .sum();
    before + inside + after
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "a day of ticks stays far below the f64 integer limit"
)]
fn ticks_of(seconds: f64) -> TimeCode {
    TimeCode::from_ticks((seconds * TICKS_PER_SECOND as f64).round() as i64)
}

fn played(ramp: Option<&Animated>, elapsed: TimeCode) -> TimeCode {
    ramp.map_or(elapsed, |ramp| {
        let points = points(ramp);
        ticks_of(played_since_first(&points, elapsed) - played_since_first(&points, TimeCode::ZERO))
    })
}

fn last_within(target: TimeCode, reached: impl Fn(TimeCode) -> TimeCode) -> TimeCode {
    let (mut low, mut high) = (-LONGEST.ticks() * 10, LONGEST.ticks() * 10);
    while low < high {
        let middle = low + (high - low + 1) / 2;
        if reached(TimeCode::from_ticks(middle)) <= target {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    TimeCode::from_ticks(low)
}

pub(crate) struct Remap {
    from: Clip,
    to: Clip,
}

impl Remap {
    fn is_flipped(&self) -> bool {
        self.from.pace.direction != self.to.pace.direction
    }

    pub(crate) fn time(&self, at: TimeCode) -> TimeCode {
        if self.from.pace.ramp.is_none() && self.to.pace.ramp.is_none() {
            let scaled = at.scaled(self.to.duration.ticks(), self.from.duration.ticks().max(1));
            return if self.is_flipped() {
                self.to.duration - scaled
            } else {
                scaled
            };
        }
        let done = self.from.consumed(at);
        if self.is_flipped() {
            self.to
                .elapsed_after(self.from.consumed(self.from.duration) - done)
        } else {
            self.to.elapsed_after(done)
        }
    }

    pub(crate) fn span(&self, start: TimeCode, end: TimeCode) -> (TimeCode, TimeCode) {
        let (start, end) = (self.time(start), self.time(end));
        (start.min(end), start.max(end))
    }

    pub(crate) fn mirrors(&self) -> bool {
        self.is_flipped()
    }

    fn animated(&self, property: &mut Animated) {
        if self.is_flipped() {
            *property = property.mirrored(self.from.duration);
            let mirrored = Self {
                from: self.from.turned(),
                to: self.to.clone(),
            };
            property.map_times(|at| mirrored.time(at));
        } else {
            property.map_times(|at| self.time(at));
        }
    }
}

impl Clip {
    pub fn speed(&self) -> Option<Speed> {
        self.content.source().map(|(_, speed)| speed)
    }

    pub fn consumed(&self, elapsed: TimeCode) -> TimeCode {
        let Some(speed) = self.speed() else {
            return elapsed;
        };
        match self.pace.direction {
            Direction::Still => TimeCode::ZERO,
            Direction::Forward | Direction::Backward => {
                speed.timeline_to_source(played(self.pace.ramp.as_ref(), elapsed))
            }
        }
    }

    fn elapsed_after(&self, consumed: TimeCode) -> TimeCode {
        let Some(speed) = self.speed() else {
            return consumed;
        };
        let Some(ramp) = &self.pace.ramp else {
            return speed.source_to_timeline(consumed);
        };
        last_within(consumed, |at| {
            speed.timeline_to_source(played(Some(ramp), at))
        })
    }

    pub fn source_range(&self) -> Option<TimeRange> {
        let (start, _) = self.content.source()?;
        let length = match self.pace.direction {
            Direction::Still => INSTANT,
            Direction::Forward | Direction::Backward => self.consumed(self.duration),
        };
        TimeRange::new(start, start + length).ok()
    }

    pub fn source_at(&self, elapsed: TimeCode) -> Option<TimeCode> {
        let (start, _) = self.content.source()?;
        let done = self.consumed(elapsed);
        let at = match self.pace.direction {
            Direction::Backward => start + self.consumed(self.duration) - done,
            Direction::Forward | Direction::Still => start + done,
        };
        Some(at)
    }

    pub fn shown_at(&self, elapsed: TimeCode, frame: TimeCode) -> Option<TimeCode> {
        if self.pace.direction != Direction::Backward {
            return self.source_at(elapsed);
        }
        let (start, _) = self.content.source()?;
        let end = self.source_at(elapsed + frame)?;
        let floor = if elapsed < self.duration {
            start
        } else {
            TimeCode::ZERO
        };
        Some(end.max(floor))
    }

    pub fn elapsed_at(&self, source: TimeCode) -> Option<TimeCode> {
        let range = self.source_range()?;
        match self.pace.direction {
            Direction::Forward => Some(self.elapsed_after(source - range.start())),
            Direction::Backward => Some(self.elapsed_after(range.end() - source)),
            Direction::Still => None,
        }
    }

    pub(crate) fn elapsed_before_slip(&self, at: TimeCode, delta: TimeCode) -> TimeCode {
        match self.pace.direction {
            Direction::Forward => self.elapsed_after(self.consumed(at) - delta),
            Direction::Backward => self.elapsed_after(self.consumed(at) + delta),
            Direction::Still => at,
        }
    }

    pub fn is_plain(&self) -> bool {
        self.pace.is_steady() && self.speed().is_none_or(|speed| speed.num() == speed.den())
    }

    fn turned(&self) -> Self {
        let mut turned = self.clone();
        turned.pace.direction = match self.pace.direction {
            Direction::Forward => Direction::Backward,
            Direction::Backward => Direction::Forward,
            Direction::Still => Direction::Still,
        };
        turned.pace.ramp = self
            .pace
            .ramp
            .as_ref()
            .map(|ramp| ramp.mirrored(self.duration));
        turned
    }

    pub(crate) fn change_pace(&mut self, speed: Speed, pace: Pace) -> Option<Remap> {
        let still = self.pace.direction == Direction::Still || pace.direction == Direction::Still;
        if still || !matches!(self.content, Content::Asset { .. } | Content::Nested { .. }) {
            return None;
        }
        let from = self.clone();
        let length = self.consumed(self.duration);
        *self.content.source_mut()?.1 = speed;
        self.pace = pace;
        self.duration = self.elapsed_after(length);
        let remap = Remap {
            from,
            to: self.clone(),
        };
        for property in self.animated_mut() {
            remap.animated(property);
        }
        Some(remap)
    }

    pub(crate) fn change_speed(&mut self, to: Speed) -> Option<Remap> {
        let mut pace = self.pace.clone();
        let from = self.speed()?;
        let after = to.source_to_timeline(from.timeline_to_source(self.duration));
        if let Some(ramp) = &mut pace.ramp {
            ramp.rescale(after, self.duration);
        }
        self.change_pace(to, pace)
    }

    pub fn paced(&self, direction: Direction) -> Pace {
        let turned = direction != self.pace.direction;
        Pace {
            direction,
            ..if turned {
                self.turned().pace
            } else {
                self.pace.clone()
            }
        }
    }

    pub fn rate_points(&self) -> Vec<RatePoint> {
        self.pace.ramp.as_ref().map_or_default(points)
    }

    pub fn ramped(&self, wanted: &[RatePoint]) -> Option<Animated> {
        let mut wanted = wanted.to_vec();
        wanted.sort_by_key(|point| point.at);
        wanted.dedup_by_key(|point| point.at);
        let speed = f64::from(self.speed()?.num()) / f64::from(self.speed()?.den());
        let position = |point: &RatePoint| self.consumed(point.at).as_seconds() / speed;
        let first = *wanted.first()?;
        let mut at = TimeCode::ZERO;
        let mut frames = Vec::with_capacity(wanted.len());
        for (index, point) in wanted.iter().enumerate() {
            if let Some(before) = index.checked_sub(1).map(|index| wanted[index]) {
                let rise = area(before.easing, 1.0);
                let average = f64::from(before.rate) + f64::from(point.rate - before.rate) * rise;
                at += ticks_of((position(point) - position(&before)) / average);
            }
            frames.push(Keyframe {
                at,
                value: point.rate,
                easing: point.easing,
            });
        }
        frames.dedup_by_key(|frame| frame.at);
        let mut ramp = Animated::Keyframes(frames);
        let skipped = ticks_of(-position(&first));
        let start = last_within(skipped, |at| played(Some(&ramp), at));
        ramp.shift(-start);
        Some(ramp)
    }

    pub fn paced_like(&self, other: &Self) -> Option<(Speed, Pace)> {
        let speed = other.speed().unwrap_or(Speed::NORMAL);
        let pace = Pace {
            ramp: None,
            ..other.pace.clone()
        };
        let mut level = self.clone();
        level.change_pace(speed, pace.clone())?;
        let points = other.rate_points();
        if points.is_empty() {
            return Some((speed, pace));
        }
        let whole = other.consumed(other.duration).as_seconds();
        let share = level.consumed(level.duration).as_seconds() / whole;
        let points: Vec<_> = points
            .into_iter()
            .map(|point| {
                let done = other.consumed(point.at).as_seconds() * share;
                RatePoint {
                    at: level.elapsed_after(ticks_of(done)),
                    ..point
                }
            })
            .collect();
        let ramp = Some(level.ramped(&points)?);
        Some((speed, Pace { ramp, ..pace }))
    }

    pub(crate) fn still_at(&self, elapsed: TimeCode, frame: TimeCode) -> Option<Self> {
        let shown = self.shown_at(elapsed, frame)?;
        let mut still = self.clone();
        *still.content.source_mut()?.0 = shown;
        still.pace = Pace {
            direction: Direction::Still,
            ..Pace::default()
        };
        still.hold_look(elapsed);
        still.transition_in = None;
        still.link = None;
        Some(still)
    }

    fn hold_look(&mut self, elapsed: TimeCode) {
        for property in self.animated_mut() {
            *property = Animated::Fixed(property.sample(elapsed));
        }
    }
}

#[cfg(test)]
mod tests;
