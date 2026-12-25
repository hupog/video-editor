use domain::{Animated, Easing, Face, Keyframe, TimeCode};

const SAME_PERSON: f32 = 0.8;
const JUMP: f32 = 0.35;
const RESIZED: f32 = 1.4;
const SHORT_LOSS: TimeCode = TimeCode::from_millis(1000);
const ADJACENT: TimeCode = TimeCode::from_millis(100);
const PLACE_WINDOW: usize = 2;
const SIZE_WINDOW: usize = 6;
const TOLERANCE: f32 = 0.03;

pub(crate) type Seen = (TimeCode, Face);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Area {
    const fn values(self) -> [f32; 4] {
        [self.x, self.y, self.width, self.height]
    }

    fn distance_to(self, other: [f32; 4]) -> f32 {
        let sizes = [self.width, self.height, self.width, self.height];
        self.values()
            .into_iter()
            .zip(other)
            .zip(sizes)
            .map(|((value, other), size)| (value - other).abs() / size)
            .fold(0.0, f32::max)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    pub(crate) at: TimeCode,
    pub(crate) area: Area,
    pub(crate) is_cut: bool,
}

fn distance(a: &Face, b: &Face) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn largest<'a>(faces: impl Iterator<Item = &'a Face>) -> Option<Face> {
    faces.max_by(|a, b| a.width.total_cmp(&b.width)).copied()
}

fn one_person(times: &[TimeCode], samples: &[Vec<Face>]) -> Vec<Seen> {
    let mut seen: Vec<Seen> = Vec::new();
    let mut before: &[Face] = &[];
    for (at, faces) in times.iter().zip(samples) {
        let is_near = |face: &Face, known: &Face| distance(face, known) < known.width * SAME_PERSON;
        let chosen = match seen.last() {
            None => largest(faces.iter()),
            Some((last, known)) => faces
                .iter()
                .filter(|face| is_near(face, known))
                .min_by(|a, b| distance(a, known).total_cmp(&distance(b, known)))
                .copied()
                .or_else(|| {
                    let is_new = |face: &&Face| !before.iter().any(|other| is_near(face, other));
                    let is_lost = *at - *last > SHORT_LOSS;
                    largest(faces.iter().filter(|face| is_lost || is_new(face)))
                }),
        };
        seen.extend(chosen.map(|face| (*at, face)));
        before = faces;
    }
    seen
}

const fn middle(a: f32, b: f32, c: f32) -> f32 {
    a.max(b).min(a.min(b).max(c))
}

fn without_outliers(seen: &[Seen]) -> Vec<Seen> {
    let mut clean = seen.to_vec();
    for (index, around) in seen.windows(3).enumerate() {
        let part =
            |of: fn(&Face) -> f32| middle(of(&around[0].1), of(&around[1].1), of(&around[2].1));
        clean[index + 1].1 = Face {
            x: part(|face| face.x),
            y: part(|face| face.y),
            width: part(|face| face.width),
        };
    }
    clean
}

fn continues(before: &Seen, after: &Seen) -> bool {
    let ratio = after.1.width / before.1.width;
    let away = after.0 - before.0;
    let reach = if away <= ADJACENT { JUMP } else { SAME_PERSON };
    away <= SHORT_LOSS
        && distance(&before.1, &after.1) < before.1.width * reach
        && (1.0 / RESIZED..RESIZED).contains(&ratio)
}

fn averaged(run: &[Seen], index: usize, window: usize, part: fn(&Face) -> f32) -> f32 {
    let is_even = |reach: &usize| {
        let before = run[index].0 - run[index - reach].0;
        let after = run[index + reach].0 - run[index].0;
        (before - after).max(after - before) <= ADJACENT
    };
    let room = window.min(index).min(run.len() - 1 - index);
    let reach = (0..=room).take_while(is_even).last().unwrap_or(0);
    let mut total = 0.0;
    let mut weights = 0.0;
    let mut weight = 0.0;
    for step in 0..=2 * reach {
        weight += if step <= reach { 1.0 } else { -1.0 };
        total += weight * part(&run[index - reach + step].1);
        weights += weight;
    }
    total / weights
}

fn smooth(run: &[Seen]) -> Vec<Seen> {
    (0..run.len())
        .map(|index| {
            let face = Face {
                x: averaged(run, index, PLACE_WINDOW, |face| face.x),
                y: averaged(run, index, PLACE_WINDOW, |face| face.y),
                width: averaged(run, index, SIZE_WINDOW, |face| face.width),
            };
            (run[index].0, face)
        })
        .collect()
}

pub(crate) fn runs(times: &[TimeCode], samples: &[Vec<Face>]) -> Vec<Vec<Seen>> {
    without_outliers(&one_person(times, samples))
        .chunk_by(continues)
        .map(smooth)
        .collect()
}

fn between(from: &Point, to: &Point, at: TimeCode) -> [f32; 4] {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "interpolation needs no more than f32 precision"
    )]
    let progress = ((at - from.at).as_seconds() / (to.at - from.at).as_seconds()) as f32;
    let (start, end) = (from.area.values(), to.area.values());
    std::array::from_fn(|index| start[index] + (end[index] - start[index]) * progress)
}

fn add_needed<'a>(run: &'a [Point], needed: &mut Vec<&'a Point>) {
    let [from, inside @ .., to] = run else {
        return;
    };
    let farthest = inside
        .iter()
        .map(|point| point.area.distance_to(between(from, to, point.at)))
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((index, error)) = farthest
        && error > TOLERANCE
    {
        add_needed(&run[..=index + 1], needed);
        needed.push(&run[index + 1]);
        add_needed(&run[index + 1..], needed);
    }
}

pub(crate) fn keyframes(points: &[Point]) -> [Animated; 4] {
    let mut frames: [Vec<Keyframe>; 4] = Default::default();
    for run in points.chunk_by(|_, next| !next.is_cut) {
        let mut needed: Vec<_> = run.first().into_iter().collect();
        add_needed(run, &mut needed);
        needed.extend(run.last().filter(|_| run.len() > 1));
        for (index, point) in needed.iter().enumerate() {
            let easing = if index + 1 == needed.len() {
                Easing::Hold
            } else {
                Easing::Linear
            };
            for (property, value) in frames.iter_mut().zip(point.area.values()) {
                property.push(Keyframe {
                    at: point.at,
                    value,
                    easing,
                });
            }
        }
    }
    frames.map(Animated::Keyframes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn face(x: f32) -> Face {
        Face {
            x,
            y: 0.4,
            width: 0.1,
        }
    }

    fn times(count: usize) -> Vec<TimeCode> {
        (0..)
            .map(|index| TimeCode::from_millis(index * 66))
            .take(count)
            .collect()
    }

    fn part(index: usize, step: f32) -> f32 {
        f32::from(u8::try_from(index).unwrap()) * step
    }

    fn mask_x(samples: &[Vec<Face>]) -> Animated {
        let points: Vec<_> = runs(&times(samples.len()), samples)
            .iter()
            .flat_map(|run| {
                run.iter().enumerate().map(|(index, (at, face))| Point {
                    at: *at,
                    area: Area {
                        x: face.x,
                        y: face.y,
                        width: face.width,
                        height: face.width,
                    },
                    is_cut: index == 0,
                })
            })
            .collect();
        let [x, ..] = keyframes(&points);
        x
    }

    fn count(animated: &Animated) -> usize {
        match animated {
            Animated::Fixed(_) => 0,
            Animated::Keyframes(frames) => frames.len(),
        }
    }

    #[test]
    fn a_walking_person_is_followed_closely_with_few_keyframes() {
        let shake = |index: usize| part(index * 7 % 3, 0.002);
        let place = |index: usize| 0.2 + part(index.min(60), 0.008);
        let samples: Vec<_> = (0..100)
            .map(|index| vec![face(place(index) + shake(index))])
            .collect();
        let x = mask_x(&samples);
        for (index, at) in times(100).into_iter().enumerate() {
            let error = (x.sample(at) - place(index)).abs();
            assert!(error < 0.012, "{error} at {index}");
        }
        assert!(count(&x) < 12, "{x:?}");
    }

    #[test]
    fn a_short_loss_is_crossed_without_taking_another_person() {
        let samples: Vec<_> = (0..40)
            .map(|index| {
                let other = Face {
                    width: 0.2,
                    ..face(0.85)
                };
                let person = face(0.2 + part(index, 0.004));
                match index {
                    0 => vec![person],
                    15..25 => vec![other],
                    _ => vec![person, other],
                }
            })
            .collect();
        let x = mask_x(&samples);
        for (index, at) in times(40).into_iter().enumerate() {
            let error = (x.sample(at) - 0.2 - part(index, 0.004)).abs();
            assert!(error < 0.01, "{error} at {index}");
        }
    }

    #[test]
    fn a_cut_jumps_at_once_and_one_wrong_detection_is_ignored() {
        let samples: Vec<_> = (0..40)
            .map(|index| match index {
                10 => vec![face(0.95)],
                0..20 => vec![face(0.3)],
                _ => vec![face(0.7)],
            })
            .collect();
        let x = mask_x(&samples);
        for (index, at) in times(40).into_iter().enumerate() {
            let place = if index < 20 { 0.3 } else { 0.7 };
            assert!((x.sample(at) - place).abs() < 0.001, "at {index}");
        }
        let just_before = times(21)[20] - TimeCode::from_millis(1);
        assert!((x.sample(just_before) - 0.3).abs() < 0.001);
    }

    #[test]
    fn a_long_loss_waits_where_the_person_was_last_seen() {
        let samples: Vec<_> = (0..60)
            .map(|index| match index {
                0..20 => vec![face(0.3)],
                20..45 => Vec::new(),
                _ => vec![face(0.7)],
            })
            .collect();
        let x = mask_x(&samples);
        assert!((x.sample(times(45)[44]) - 0.3).abs() < 0.001);
        assert!((x.sample(times(46)[45]) - 0.7).abs() < 0.001);
        assert_eq!(runs(&times(3), &vec![Vec::new(); 3]).len(), 0);
    }
}
