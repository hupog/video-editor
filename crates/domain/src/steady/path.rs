use crate::ids::AssetId;
use crate::time::{TimeCode, TimeRange};
use crate::timeline::LONGEST_EDIT;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const MAX_CAMERA_STEPS: usize = 216_000;
const TIMING_MARGIN: TimeCode = TimeCode::from_millis(1);
const GAP: i64 = TimeCode::from_millis(1).ticks() / 10;
const PER_WIDTH: f32 = 65_536.0;
const PER_RADIAN: f32 = 50_000.0;
const CUT: i16 = i16::MIN;
const DIGITS: usize = 20;
const MAX_SIDE: u32 = 65_535;
const MAX_TALLNESS: u32 = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraMove {
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub growth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenFrame {
    pub at: TimeCode,
    pub moved: Option<CameraMove>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    gap: u16,
    x: i16,
    y: i16,
    turn: i16,
    growth: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RawPath", into = "RawPath")]
pub struct CameraPath {
    asset: AssetId,
    range: TimeRange,
    size: (u32, u32),
    first: TimeCode,
    #[schemars(skip)]
    steps: Vec<Step>,
    #[schemars(skip)]
    times: Vec<TimeCode>,
}

#[derive(Clone, Serialize, Deserialize, JsonSchema)]
struct RawPath {
    asset: AssetId,
    range: TimeRange,
    size: (u32, u32),
    first: TimeCode,
    steps: String,
}

fn stored(value: f32, scale: f32) -> Option<i16> {
    let scaled = (value * scale).round();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value was compared with the limits of the type"
    )]
    (scaled.abs() <= f32::from(i16::MAX)).then_some(scaled as i16)
}

impl Step {
    fn new(gap: u16, moved: Option<CameraMove>) -> Self {
        let kept = moved.and_then(|moved| {
            Some(Self {
                gap,
                x: stored(moved.x, PER_WIDTH)?,
                y: stored(moved.y, PER_WIDTH)?,
                turn: stored(moved.turn, PER_RADIAN)?,
                growth: stored(moved.growth, PER_RADIAN)?,
            })
        });
        kept.unwrap_or(Self {
            gap,
            x: CUT,
            y: 0,
            turn: 0,
            growth: 0,
        })
    }

    fn moved(self) -> Option<CameraMove> {
        (self.x != CUT).then(|| CameraMove {
            x: f32::from(self.x) / PER_WIDTH,
            y: f32::from(self.y) / PER_WIDTH,
            turn: f32::from(self.turn) / PER_RADIAN,
            growth: f32::from(self.growth) / PER_RADIAN,
        })
    }

    fn written(self) -> String {
        let [x, y, turn, growth] = [self.x, self.y, self.turn, self.growth].map(i16::cast_unsigned);
        format!("{:04x}{x:04x}{y:04x}{turn:04x}{growth:04x}", self.gap)
    }

    fn read(text: &str) -> Option<Self> {
        let part = |index: usize| {
            let digits = text.get(index * 4..index * 4 + 4)?;
            u16::from_str_radix(digits, 16).ok()
        };
        Some(Self {
            gap: part(0)?,
            x: part(1)?.cast_signed(),
            y: part(2)?.cast_signed(),
            turn: part(3)?.cast_signed(),
            growth: part(4)?.cast_signed(),
        })
    }
}

fn is_inside(at: TimeCode) -> bool {
    (TimeCode::ZERO..=LONGEST_EDIT).contains(&at)
}

impl CameraPath {
    pub fn new(
        asset: AssetId,
        range: TimeRange,
        size: (u32, u32),
        frames: &[SeenFrame],
    ) -> Option<Self> {
        let first = frames.first()?.at;
        if !frames.iter().all(|frame| is_inside(frame.at)) {
            return None;
        }
        let mut steps = Vec::with_capacity(frames.len());
        let mut reached = 0;
        for (index, frame) in frames.iter().enumerate() {
            let mut left = ((frame.at - first).ticks() + GAP / 2) / GAP - reached;
            if left <= 0 && index > 0 {
                continue;
            }
            reached += left;
            while left > i64::from(u16::MAX) {
                steps.push(Step::new(u16::MAX, Some(CameraMove::default())));
                left -= i64::from(u16::MAX);
            }
            steps.push(Step::new(
                u16::try_from(left).unwrap_or(u16::MAX),
                frame.moved.filter(|_| index > 0),
            ));
        }
        Self::checked(asset, range, size, first, steps)
    }

    fn checked(
        asset: AssetId,
        range: TimeRange,
        size: (u32, u32),
        first: TimeCode,
        steps: Vec<Step>,
    ) -> Option<Self> {
        let (width, height) = size;
        let is_picture = [width, height]
            .iter()
            .all(|side| (1..=MAX_SIDE).contains(side))
            && width <= height * MAX_TALLNESS
            && height <= width * MAX_TALLNESS;
        if !is_picture
            || ![range.start(), range.end(), first]
                .into_iter()
                .all(is_inside)
            || !(1..=MAX_CAMERA_STEPS).contains(&steps.len())
        {
            return None;
        }
        let times = steps
            .iter()
            .scan(first, |at, step| {
                *at += TimeCode::from_ticks(i64::from(step.gap) * GAP);
                Some(*at)
            })
            .collect();
        Some(Self {
            asset,
            range,
            size,
            first,
            steps,
            times,
        })
    }

    pub const fn asset(&self) -> AssetId {
        self.asset
    }

    pub const fn range(&self) -> TimeRange {
        self.range
    }

    pub const fn len(&self) -> usize {
        self.steps.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes stay below the f32 integer limit"
    )]
    pub const fn tallness(&self) -> f32 {
        self.size.1 as f32 / self.size.0 as f32
    }

    pub(super) fn frame_at(&self, source: TimeCode) -> usize {
        let after = self
            .times
            .partition_point(|at| *at <= source + TIMING_MARGIN);
        after.saturating_sub(1)
    }

    pub(super) fn time(&self, index: usize) -> TimeCode {
        self.times.get(index).copied().unwrap_or_default()
    }

    pub(super) fn moved(&self, index: usize) -> Option<CameraMove> {
        self.steps
            .get(index)
            .filter(|_| index > 0)
            .and_then(|step| step.moved())
    }
}

impl From<CameraPath> for RawPath {
    fn from(path: CameraPath) -> Self {
        Self {
            asset: path.asset,
            range: path.range,
            size: path.size,
            first: path.first,
            steps: path.steps.iter().map(|step| step.written()).collect(),
        }
    }
}

impl TryFrom<RawPath> for CameraPath {
    type Error = &'static str;

    fn try_from(raw: RawPath) -> Result<Self, Self::Error> {
        const WRONG: &str = "the movement of a camera is not valid";
        if raw.steps.len() > MAX_CAMERA_STEPS * DIGITS || !raw.steps.is_ascii() {
            return Err(WRONG);
        }
        let steps: Option<Vec<_>> = raw
            .steps
            .as_bytes()
            .chunks(DIGITS)
            .map(|digits| Step::read(std::str::from_utf8(digits).ok()?))
            .collect();
        steps
            .and_then(|steps| Self::checked(raw.asset, raw.range, raw.size, raw.first, steps))
            .ok_or(WRONG)
    }
}
