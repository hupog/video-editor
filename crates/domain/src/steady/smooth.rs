use super::{CameraPath, Steady, SteadyView};
use crate::time::{TimeCode, TimeRange};

const SHORTEST_SPREAD: f32 = 0.05;
const LONGEST_SPREAD: f32 = 1.5;
const REACH: f32 = 2.5;
const MAX_STEPS: usize = 1000;
const EASE: f32 = 0.5;
const THINNEST: f32 = 0.015;
const HALVINGS: usize = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    turn: f32,
    growth: f32,
    x: f32,
    y: f32,
}

impl Place {
    fn moved(self, by: Self) -> Self {
        let (sin, cos) = by.turn.sin_cos();
        let growth = by.growth.exp();
        Self {
            turn: self.turn + by.turn,
            growth: self.growth + by.growth,
            x: (self.x * cos - self.y * sin) * growth + by.x,
            y: (self.x * sin + self.y * cos) * growth + by.y,
        }
    }

    fn undone(self) -> Self {
        let (sin, cos) = self.turn.sin_cos();
        let growth = (-self.growth).exp();
        Self {
            turn: -self.turn,
            growth: -self.growth,
            x: -(self.x * cos + self.y * sin) * growth,
            y: -(self.y * cos - self.x * sin) * growth,
        }
    }

    fn is_finite(self) -> bool {
        [self.turn, self.growth, self.x, self.y]
            .iter()
            .all(|value| value.is_finite())
    }

    fn part(self, share: f32) -> Self {
        Self {
            turn: self.turn * share,
            growth: self.growth * share,
            x: self.x * share,
            y: self.y * share,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            turn: self.turn + other.turn,
            growth: self.growth + other.growth,
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }

    fn view(self, zoom: f32) -> SteadyView {
        let back = self.undone();
        SteadyView {
            turn: back.turn,
            zoom: zoom * self.growth.exp(),
            x: back.x,
            y: back.y,
        }
    }

    fn needed(self, tallness: f32) -> f32 {
        let view = self.view(1.0);
        let (sin, cos) = view.turn.sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        let half = [0.5, tallness / 2.0];
        let across = (half[0] * cos + half[1] * sin) / view.zoom;
        let down = (half[0] * sin + half[1] * cos) / view.zoom;
        let room = [half[0] - view.x.abs(), half[1] - view.y.abs()];
        if room[0] <= 0.0 || room[1] <= 0.0 {
            return f32::INFINITY;
        }
        (across / room[0]).max(down / room[1])
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a window needs no more than f32 precision"
)]
fn seconds(length: TimeCode) -> f32 {
    length.as_seconds() as f32
}

fn step(path: &CameraPath, after: usize) -> Option<(Place, f32)> {
    let moved = path.moved(after)?;
    let place = Place {
        turn: moved.turn,
        growth: moved.growth,
        x: moved.x,
        y: moved.y,
    };
    Some((place, seconds(path.time(after) - path.time(after - 1))))
}

#[derive(Default)]
struct Trend {
    weights: f32,
    times: f32,
    squares: f32,
    places: Place,
    slopes: Place,
}

impl Trend {
    fn add(&mut self, weight: f32, time: f32, place: Place) {
        self.weights += weight;
        self.times += weight * time;
        self.squares += weight * time * time;
        self.places = self.places.plus(place.part(weight));
        self.slopes = self.slopes.plus(place.part(weight * time));
    }

    fn now(&self) -> Place {
        let spread = self.weights * self.squares - self.times * self.times;
        if spread <= 1e-6 * self.weights * self.weights {
            return self.places.part(1.0 / self.weights);
        }
        let places = self.places.part(self.squares / spread);
        places.plus(self.slopes.part(-self.times / spread))
    }
}

struct Nearby {
    places: Vec<(f32, Place)>,
    center: usize,
}

impl Nearby {
    fn of(path: &CameraPath, index: usize, reach: f32) -> Self {
        let side = |is_forward: bool| {
            let (mut place, mut away, mut kept) = (Place::default(), 0.0, 0.0);
            let mut found = Vec::new();
            for count in 0..MAX_STEPS {
                let next = if is_forward {
                    step(path, index + count + 1)
                } else {
                    let after = index.checked_sub(count);
                    let known = after.and_then(|after| step(path, after));
                    known.map(|(moved, gap)| (moved.undone(), gap))
                };
                let Some((moved, gap)) = next else {
                    break;
                };
                away += gap;
                if away > reach {
                    break;
                }
                place = place.moved(moved);
                if away - kept >= THINNEST {
                    kept = away;
                    found.push((if is_forward { away } else { -away }, place));
                }
            }
            found
        };
        let mut places = side(false);
        places.reverse();
        let center = places.len();
        places.push((0.0, Place::default()));
        places.extend(side(true));
        Self { places, center }
    }

    fn correction(&self, index: usize, spread: f32) -> Place {
        let (at, own) = self.places[index];
        let reach = spread * REACH;
        let first = self.places.partition_point(|(time, _)| *time < at - reach);
        let near = self.places[first..]
            .iter()
            .take_while(|(time, _)| *time <= at + reach);
        let mut trend = Trend::default();
        for (time, place) in near {
            let away = time - at;
            let weight = (-0.5 * (away / spread).powi(2)).exp();
            trend.add(weight, away, *place);
        }
        let correction = own.undone().moved(trend.now());
        if correction.is_finite() {
            correction
        } else {
            Place::default()
        }
    }
}

fn spread(strength: f32) -> f32 {
    (strength * LONGEST_SPREAD).max(SHORTEST_SPREAD)
}

fn share_that_fits(whole: Place, tallness: f32, zoom: f32) -> f32 {
    if whole.needed(tallness) <= zoom {
        return 1.0;
    }
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..HALVINGS {
        let middle = f32::midpoint(low, high);
        if whole.part(middle).needed(tallness) <= zoom {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

fn eased(shares: &[(f32, f32)]) -> f32 {
    let lowest = |at: f32| {
        let near = shares.iter().filter(|(time, _)| (time - at).abs() <= EASE);
        near.map(|(_, share)| *share).fold(1.0, f32::min)
    };
    let (mut total, mut weights) = (0.0, 0.0);
    for (time, _) in shares.iter().filter(|(time, _)| time.abs() < EASE) {
        let weight = EASE - time.abs();
        total += lowest(*time) * weight;
        weights += weight;
    }
    total / weights
}

pub(super) fn view(path: &CameraPath, steady: Steady, source: TimeCode) -> SteadyView {
    let (index, spread) = (path.frame_at(source), spread(steady.strength));
    let nearby = Nearby::of(path, index, 2.0 * EASE + spread * REACH);
    let whole = nearby.correction(nearby.center, spread);
    let shares: Vec<_> = (0..nearby.places.len())
        .filter(|place| nearby.places[*place].0.abs() <= 2.0 * EASE)
        .map(|place| {
            let own = nearby.correction(place, spread);
            let share = share_that_fits(own, path.tallness(), steady.zoom);
            (nearby.places[place].0, share)
        })
        .collect();
    whole.part(eased(&shares)).view(steady.zoom)
}

pub(super) fn zoom_needed(path: &CameraPath, range: TimeRange, strength: f32, usual: f32) -> f32 {
    let spread = spread(strength);
    let (from, to) = (path.frame_at(range.start()), path.frame_at(range.end()));
    let mut needs: Vec<f32> = (from..=to)
        .map(|index| {
            let nearby = Nearby::of(path, index, spread * REACH);
            nearby
                .correction(nearby.center, spread)
                .needed(path.tallness())
        })
        .collect();
    needs.sort_by(f32::total_cmp);
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a place in a bounded list"
    )]
    let place = ((needs.len().saturating_sub(1)) as f32 * usual).ceil() as usize;
    needs
        .get(place)
        .copied()
        .unwrap_or(1.0)
        .clamp(1.0, Steady::MAX_ZOOM)
}
