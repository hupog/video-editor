use super::grey::{Grey, Level};

const CELL: usize = 20;
const MARGIN: usize = 8;
const CANDIDATE_STEP: usize = 4;
const CORNER_REACH: usize = 3;
const DETAIL: f32 = 3.0;
const REACH: i32 = 5;
const PATCH: usize = 11 * 11;
const ROUNDS: usize = 10;
const SETTLED: f32 = 0.01;
const DIFFERENT: f32 = 12.0;
const AGREED: f32 = 0.8;
const TRIES: usize = 120;
const FEWEST: usize = 8;
const AGREEING: f32 = 0.25;
const MOST_TURN: f32 = 0.35;
const MOST_GROWTH: f32 = 0.25;

pub(super) type Corner = [f32; 2];
type Pair = ([f32; 2], [f32; 2]);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Similarity {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) turn: f32,
    pub(super) growth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Link {
    Flat,
    Lost,
    Moved(Similarity),
}

impl Similarity {
    pub(super) fn reach(self, grey: &Grey) -> f32 {
        let [width, height] = grey.size();
        let corner = width.hypot(height) / 2.0;
        self.x.hypot(self.y) + corner * (self.turn.abs() + self.growth.abs())
    }

    #[expect(clippy::cast_precision_loss, reason = "a loss lasts a few frames")]
    pub(super) fn shared_by(self, frames: usize) -> Self {
        let share = 1.0 / frames as f32;
        Self {
            x: self.x * share,
            y: self.y * share,
            turn: self.turn * share,
            growth: self.growth * share,
        }
    }

    fn placed(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.turn.sin_cos();
        let growth = self.growth.exp();
        [
            (x * cos - y * sin) * growth + self.x,
            (x * sin + y * cos) * growth + self.y,
        ]
    }

    fn fits(self, (from, to): &Pair) -> bool {
        let [x, y] = self.placed(*from);
        (x - to[0]).hypot(y - to[1]) < AGREED
    }

    fn is_likely(self) -> bool {
        self.turn.abs() < MOST_TURN && self.growth.abs() < MOST_GROWTH
    }
}

fn detail(level: &Level, x: usize, y: usize) -> f32 {
    let (mut across, mut down, mut mixed) = (0.0_f32, 0.0, 0.0);
    for row in y - CORNER_REACH..=y + CORNER_REACH {
        for column in x - CORNER_REACH..=x + CORNER_REACH {
            let gx = (level.at(column + 1, row) - level.at(column - 1, row)) / 2.0;
            let gy = (level.at(column, row + 1) - level.at(column, row - 1)) / 2.0;
            across += gx * gx;
            down += gy * gy;
            mixed += gx * gy;
        }
    }
    let half = f32::midpoint(across, down);
    let away = ((across - down) / 2.0).hypot(mixed);
    let side = 2 * CORNER_REACH + 1;
    #[expect(clippy::cast_precision_loss, reason = "a tiny window")]
    let area = (side * side) as f32;
    (half - away) / area
}

pub(super) fn corners(grey: &Grey) -> Vec<Corner> {
    let level = &grey.levels[0];
    let (right, bottom) = (
        level.width.saturating_sub(MARGIN),
        level.height.saturating_sub(MARGIN),
    );
    let mut found = Vec::new();
    for top in (MARGIN..bottom).step_by(CELL) {
        for left in (MARGIN..right).step_by(CELL) {
            let rows = (top..(top + CELL).min(bottom)).step_by(CANDIDATE_STEP);
            let places = rows.flat_map(|y| {
                (left..(left + CELL).min(right))
                    .step_by(CANDIDATE_STEP)
                    .map(move |x| (x, y))
            });
            let best = places
                .map(|(x, y)| (detail(level, x, y), x, y))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((strength, x, y)) = best
                && strength > DETAIL
            {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "reduced pictures have a few hundred pixels"
                )]
                found.push([x as f32, y as f32]);
            }
        }
    }
    found
}

struct Patch {
    values: [f32; PATCH],
    slopes: [[f32; 2]; PATCH],
    inverse: [f32; 3],
}

fn offsets() -> impl Iterator<Item = (f32, f32)> {
    let side = |place: i32| f32::from(i16::try_from(place).unwrap_or_default());
    (-REACH..=REACH)
        .flat_map(move |down| (-REACH..=REACH).map(move |across| (side(across), side(down))))
}

#[expect(clippy::cast_precision_loss, reason = "a tiny window")]
fn mean(values: impl Iterator<Item = f32>) -> f32 {
    values.sum::<f32>() / PATCH as f32
}

impl Patch {
    fn of(level: &Level, [x, y]: [f32; 2]) -> Option<Self> {
        let mut values = [0.0; PATCH];
        let mut slopes = [[0.0; 2]; PATCH];
        for (index, (across, down)) in offsets().enumerate() {
            let (x, y) = (x + across, y + down);
            values[index] = level.between(x, y);
            slopes[index] = [
                (level.between(x + 1.0, y) - level.between(x - 1.0, y)) / 2.0,
                (level.between(x, y + 1.0) - level.between(x, y - 1.0)) / 2.0,
            ];
        }
        for axis in 0..2 {
            let usual = mean(slopes.iter().map(|slope| slope[axis]));
            for slope in &mut slopes {
                slope[axis] -= usual;
            }
        }
        let product =
            |a: usize, b: usize| -> f32 { slopes.iter().map(|slope| slope[a] * slope[b]).sum() };
        let (across, mixed, down) = (product(0, 0), product(0, 1), product(1, 1));
        let area = across * down - mixed * mixed;
        (area > 1.0).then_some(Self {
            values,
            slopes,
            inverse: [down / area, -mixed / area, across / area],
        })
    }

    fn refined(&self, level: &Level, [x, y]: [f32; 2], start: [f32; 2]) -> ([f32; 2], f32) {
        let mut moved = start;
        let mut left = f32::INFINITY;
        for _ in 0..ROUNDS {
            let mut changes = [0.0; PATCH];
            for (index, (across, down)) in offsets().enumerate() {
                let now = level.between(x + across + moved[0], y + down + moved[1]);
                changes[index] = now - self.values[index];
            }
            let usual = mean(changes.iter().copied());
            left = mean(changes.iter().map(|change| (change - usual).abs()));
            let mut pull = [0.0_f32; 2];
            for (change, slope) in changes.iter().zip(&self.slopes) {
                pull[0] += change * slope[0];
                pull[1] += change * slope[1];
            }
            let step = [
                self.inverse[0] * pull[0] + self.inverse[1] * pull[1],
                self.inverse[1] * pull[0] + self.inverse[2] * pull[1],
            ];
            moved = [moved[0] - step[0], moved[1] - step[1]];
            if step[0].hypot(step[1]) < SETTLED {
                break;
            }
        }
        (moved, left)
    }
}

fn followed(from: &Grey, to: &Grey, [x, y]: Corner) -> Option<[f32; 2]> {
    let mut moved = [0.0_f32; 2];
    let mut left = f32::INFINITY;
    let levels = from.levels.iter().zip(&to.levels).enumerate();
    for (depth, (from, to)) in levels.rev() {
        let scale = f32::from(1_u16 << depth);
        let place = [(x + 0.5) / scale - 0.5, (y + 0.5) / scale - 0.5];
        let start = [moved[0] / scale, moved[1] / scale];
        let Some(patch) = Patch::of(from, place) else {
            continue;
        };
        let (found, rest) = patch.refined(to, place, start);
        moved = [found[0] * scale, found[1] * scale];
        left = rest;
    }
    let [width, height] = to.size();
    let end = [x + moved[0], y + moved[1]];
    let is_inside = (2.0..width - 3.0).contains(&end[0]) && (2.0..height - 3.0).contains(&end[1]);
    (is_inside && left < DIFFERENT).then_some(end)
}

fn fitted(pairs: &[Pair]) -> Option<Similarity> {
    let count = f32::from(u16::try_from(pairs.len()).ok().filter(|count| *count > 1)?);
    let center = |side: fn(&Pair) -> [f32; 2]| {
        let sum = pairs
            .iter()
            .map(side)
            .fold([0.0, 0.0], |sum, own| [sum[0] + own[0], sum[1] + own[1]]);
        [sum[0] / count, sum[1] / count]
    };
    let (from, to) = (center(|pair| pair.0), center(|pair| pair.1));
    let (mut along, mut across, mut size) = (0.0_f32, 0.0, 0.0);
    for (a, b) in pairs {
        let (a, b) = (
            [a[0] - from[0], a[1] - from[1]],
            [b[0] - to[0], b[1] - to[1]],
        );
        along += a[0] * b[0] + a[1] * b[1];
        across += a[0] * b[1] - a[1] * b[0];
        size += a[0] * a[0] + a[1] * a[1];
    }
    let growth = along.hypot(across) / size;
    if size < 1.0 || !growth.is_finite() || growth <= 0.0 {
        return None;
    }
    let turned = Similarity {
        x: 0.0,
        y: 0.0,
        turn: across.atan2(along),
        growth: growth.ln(),
    };
    let [x, y] = turned.placed(from);
    Some(Similarity {
        x: to[0] - x,
        y: to[1] - y,
        ..turned
    })
}

struct Dice(u32);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as usize % sides
    }
}

fn agreed(pairs: &[Pair], reach: f32) -> Option<(Similarity, usize)> {
    if pairs.len() < FEWEST {
        return None;
    }
    let vote = |pair: &Pair| 1.0 + 2.0 * pair.0[0].hypot(pair.0[1]) / reach;
    let mut dice = Dice(7);
    let mut best: Option<(f32, Similarity)> = None;
    for _ in 0..TRIES {
        let (a, b) = (pairs[dice.roll(pairs.len())], pairs[dice.roll(pairs.len())]);
        if (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]) < reach / 4.0 {
            continue;
        }
        let Some(guess) = fitted(&[a, b]).filter(|guess| guess.is_likely()) else {
            continue;
        };
        let votes: f32 = pairs.iter().filter(|pair| guess.fits(pair)).map(vote).sum();
        if best.is_none_or(|(most, _)| votes > most) {
            best = Some((votes, guess));
        }
    }
    let (_, mut found) = best?;
    let mut count = 0;
    for _ in 0..3 {
        let near: Vec<_> = pairs
            .iter()
            .filter(|pair| found.fits(pair))
            .copied()
            .collect();
        count = near.len();
        found = fitted(&near)?;
    }
    found.is_likely().then_some((found, count))
}

pub(super) fn link(from: &Grey, corners: &[Corner], to: &Grey) -> Link {
    if corners.len() < FEWEST {
        return Link::Flat;
    }
    let [width, height] = from.size();
    let center = [(width - 1.0) / 2.0, (height - 1.0) / 2.0];
    let centered = |[x, y]: [f32; 2]| [x - center[0], y - center[1]];
    let pairs: Vec<Pair> = corners
        .iter()
        .filter_map(|corner| Some((centered(*corner), centered(followed(from, to, *corner)?))))
        .collect();
    #[expect(clippy::cast_precision_loss, reason = "a few hundred corners")]
    let fewest = corners.len() as f32 * AGREEING;
    #[expect(clippy::cast_precision_loss, reason = "a few hundred corners")]
    let is_enough = |count: usize| count >= FEWEST && count as f32 >= fewest;
    agreed(&pairs, width.hypot(height) / 2.0)
        .filter(|(_, count)| is_enough(*count))
        .map_or(Link::Lost, |(moved, _)| Link::Moved(moved))
}
