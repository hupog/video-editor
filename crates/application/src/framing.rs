use domain::{Animated, Corner, Easing, Face, Fit, Keyframe, TimeCode, Transform};

const COMFORT: f32 = 0.12;
const CUT: f32 = 0.35;
const EYE_LINE: f32 = 0.42;
const SAME_PERSON: f32 = 0.15;
const LEAD: TimeCode = TimeCode::from_millis(250);
const TRAVEL: TimeCode = TimeCode::from_millis(700);
const SETTLED: usize = 6;
const MARGIN: f32 = 0.05;
const TALL_MARGINS: (f32, f32) = (0.08, 0.2);
const CENTERED: f32 = 0.01;
const OVERLAY: f32 = 0.7;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown {
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Shown {
    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes stay below the f32 integer limit"
    )]
    pub(crate) fn covering(picture: (u32, u32), canvas: (u32, u32), scale: f32) -> Self {
        let ratios = (
            picture.0.max(1) as f32 / canvas.0 as f32,
            picture.1.max(1) as f32 / canvas.1 as f32,
        );
        let factor = scale / ratios.0.min(ratios.1);
        Self {
            width: ratios.0 * factor,
            height: ratios.1 * factor,
        }
    }
}

fn rescaled(property: &Animated, from: f32, to: f32) -> Animated {
    let room = ((to - 1.0) / 2.0).max(0.0);
    let change = |value: f32| (value * to / from).clamp(-room, room);
    match property {
        Animated::Fixed(value) => Animated::Fixed(change(*value)),
        Animated::Keyframes(frames) => Animated::Keyframes(
            frames
                .iter()
                .map(|frame| Keyframe {
                    value: change(frame.value),
                    ..*frame
                })
                .collect(),
        ),
    }
}

fn contained(picture: (f32, f32), canvas: (f32, f32)) -> f32 {
    (canvas.0 / picture.0).min(canvas.1 / picture.1)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay below the f32 integer limit"
)]
const fn size((width, height): (u32, u32)) -> (f32, f32) {
    (at_least_one(width) as f32, at_least_one(height) as f32)
}

const fn at_least_one(side: u32) -> u32 {
    if side == 0 { 1 } else { side }
}

pub(crate) fn overlay(
    picture: (u32, u32),
    canvas: (u32, u32),
    share: f32,
    corner: Corner,
) -> Transform {
    let (picture, canvas) = (size(picture), size(canvas));
    let side = canvas.0.min(canvas.1) * share;
    let factor = contained(picture, (side, side));
    let (top, bottom) = if canvas.1 > canvas.0 {
        TALL_MARGINS
    } else {
        (MARGIN, MARGIN)
    };
    let half = (
        picture.0 * factor / canvas.0 / 2.0,
        picture.1 * factor / canvas.1 / 2.0,
    );
    let (left, right) = (half.0 + MARGIN - 0.5, 0.5 - MARGIN - half.0);
    let (above, below) = (half.1 + top - 0.5, 0.5 - bottom - half.1);
    let (x, y) = match corner {
        Corner::TopLeft => (left, above),
        Corner::TopRight => (right, above),
        Corner::BottomLeft => (left, below),
        Corner::BottomRight => (right, below),
    };
    Transform {
        fit: Fit::Contain,
        x: Animated::Fixed(x),
        y: Animated::Fixed(y),
        scale: Animated::Fixed(factor / contained(picture, canvas)),
        ..Transform::default()
    }
}

fn reframed_overlay(
    transform: &Transform,
    picture: (u32, u32),
    from: (u32, u32),
    to: (u32, u32),
) -> Option<Transform> {
    let (Animated::Fixed(x), Animated::Fixed(y), Animated::Fixed(scale)) =
        (&transform.x, &transform.y, &transform.scale)
    else {
        return None;
    };
    let (picture, from, to) = (size(picture), size(from), size(to));
    let before = contained(picture, from) * scale;
    let after = before * to.0.min(to.1) / from.0.min(from.1);
    let kept = |place: f32, length: f32, from: f32, to: f32| {
        if place.abs() < CENTERED {
            return place;
        }
        let margin = 0.5 - place.abs() - length * before / from / 2.0;
        (0.5 - margin - length * after / to / 2.0).copysign(place)
    };
    Some(Transform {
        x: Animated::Fixed(kept(*x, picture.0, from.0, to.0)),
        y: Animated::Fixed(kept(*y, picture.1, from.1, to.1)),
        scale: Animated::Fixed(after / contained(picture, to)),
        ..transform.clone()
    })
}

pub(crate) fn reframed(
    transform: &Transform,
    picture: (u32, u32),
    from: (u32, u32),
    to: (u32, u32),
) -> Option<Transform> {
    let scale = transform.scale.sample(TimeCode::ZERO);
    if transform.fit == Fit::Contain && scale < OVERLAY {
        return reframed_overlay(transform, picture, from, to);
    }
    if transform.fit != Fit::Cover || scale < 1.0 {
        return None;
    }
    let before = Shown::covering(picture, from, scale);
    let after = Shown::covering(picture, to, scale);
    let changed = Transform {
        x: rescaled(&transform.x, before.width, after.width),
        y: rescaled(&transform.y, before.height, after.height),
        ..transform.clone()
    };
    (changed != *transform).then_some(changed)
}

fn followed(samples: &[Vec<Face>]) -> Vec<Option<Face>> {
    let mut current: Option<Face> = None;
    samples
        .iter()
        .map(|faces| {
            let largest = faces.iter().max_by(|a, b| a.width.total_cmp(&b.width));
            let same = current.and_then(|known| {
                let distance = |face: &&Face| (face.x - known.x).hypot(face.y - known.y);
                faces
                    .iter()
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                    .filter(|face| distance(face) < SAME_PERSON)
            });
            let chosen = same.or(largest).copied();
            current = chosen.or(current);
            chosen
        })
        .collect()
}

fn median(values: &[f32]) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[sorted.len() / 2]
}

struct Move {
    from: TimeCode,
    until: TimeCode,
    start: f32,
    end: f32,
    easing: Easing,
}

fn path(points: &[(TimeCode, f32)]) -> Animated {
    let ahead = |index: usize| {
        let next: Vec<f32> = points[index..]
            .iter()
            .take(SETTLED)
            .map(|point| point.1)
            .collect();
        median(&next)
    };
    let first = ahead(0);
    let mut camera = first;
    let mut moves: Vec<Move> = Vec::new();
    for index in 1..points.len() {
        let (at, value) = points[index];
        let target = ahead(index);
        let busy_until = moves.last().map_or(TimeCode::ZERO, |last| last.until);
        if at < busy_until || (target - camera).abs() < COMFORT || (value - camera).abs() < COMFORT
        {
            continue;
        }
        let jumped = (value - points[index - 1].1).abs() > CUT;
        let (from, until, easing) = if jumped {
            (points[index - 1].0, at, Easing::Hold)
        } else {
            let from = (at - LEAD).max(busy_until);
            (from, from + TRAVEL, Easing::Smooth)
        };
        moves.push(Move {
            from,
            until,
            start: camera,
            end: target,
            easing,
        });
        camera = target;
    }
    for index in 1..moves.len() {
        if moves[index].from == moves[index - 1].until {
            for part in &mut moves[index - 1..=index] {
                if part.easing == Easing::Smooth {
                    part.easing = Easing::Linear;
                }
            }
        }
    }
    moves.iter().fold(Animated::Fixed(first), |path, part| {
        let keyframe = |at, value, easing| Keyframe { at, value, easing };
        path.with_keyframe(keyframe(part.from, part.start, part.easing))
            .with_keyframe(keyframe(part.until, part.end, Easing::Hold))
    })
}

pub(crate) fn follow(
    times: &[TimeCode],
    samples: &[Vec<Face>],
    shown: Shown,
) -> Option<(Animated, Animated)> {
    let faces: Vec<_> = times
        .iter()
        .zip(followed(samples))
        .filter_map(|(at, face)| Some((*at, face?)))
        .collect();
    if faces.is_empty() {
        return None;
    }
    let offset = |place: f32, length: f32, goal: f32| {
        let room = ((length - 1.0) / 2.0).max(0.0);
        (goal - 0.5 - (place - 0.5) * length).clamp(-room, room)
    };
    let across: Vec<_> = faces
        .iter()
        .map(|(at, face)| (*at, offset(face.x, shown.width, 0.5)))
        .collect();
    let down: Vec<_> = faces
        .iter()
        .map(|(at, face)| (*at, offset(face.y, shown.height, EYE_LINE)))
        .collect();
    Some((path(&across), path(&down)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE_IN_VERTICAL: ((u32, u32), (u32, u32)) = ((1920, 1080), (1080, 1920));

    fn shown() -> Shown {
        Shown::covering(WIDE_IN_VERTICAL.0, WIDE_IN_VERTICAL.1, 1.0)
    }

    const fn face(x: f32, width: f32) -> Face {
        Face { x, y: 0.4, width }
    }

    fn times(count: i64) -> Vec<TimeCode> {
        (0..count)
            .map(|index| TimeCode::from_millis(index * 125))
            .collect()
    }

    fn center_of(x: f32, offset: f32) -> f32 {
        0.5 + (x - 0.5) * shown().width + offset
    }

    #[test]
    fn a_still_person_is_centered_without_moving_the_camera() {
        let samples: Vec<_> = (0..40)
            .map(|index| vec![face(0.3 + f32::from(index % 3_u8) * 0.004, 0.1)])
            .collect();
        let (x, y) = follow(&times(40), &samples, shown()).unwrap();
        let Animated::Fixed(offset) = x else {
            panic!("the camera moved: {x:?}");
        };
        assert!((center_of(0.3, offset) - 0.5).abs() < 0.05);
        assert_eq!(y, Animated::Fixed(0.0));
    }

    #[test]
    fn a_walking_person_stays_inside_and_the_picture_always_covers() {
        let place = |index: usize| {
            let step = f32::from(u8::try_from(index).unwrap());
            0.1 + step * 0.01
        };
        let samples: Vec<_> = (0..80).map(|index| vec![face(place(index), 0.1)]).collect();
        let times = times(80);
        let (x, _) = follow(&times, &samples, shown()).unwrap();
        let room = (shown().width - 1.0) / 2.0;
        for (index, at) in times.iter().enumerate() {
            let offset = x.sample(*at);
            assert!(offset.abs() <= room + 1e-4);
            let center = center_of(place(index), offset);
            assert!((0.2..=0.8).contains(&center), "{center} at {at:?}");
        }
    }

    #[test]
    fn a_cut_jumps_and_a_second_person_does_not_steal_the_camera() {
        let samples: Vec<_> = (0..40)
            .map(|index| match index {
                0..20 => vec![
                    face(0.3, 0.1),
                    face(0.8, 0.09 + 0.02 * f32::from(index % 2_u8)),
                ],
                _ => vec![face(0.7, 0.1)],
            })
            .collect();
        let times = times(40);
        let (x, _) = follow(&times, &samples, shown()).unwrap();
        for (index, at) in times.iter().enumerate() {
            let place = if index < 20 { 0.3 } else { 0.7 };
            let center = center_of(place, x.sample(*at));
            assert!((center - 0.5).abs() < 0.05, "{center} at {index}");
        }
    }

    #[test]
    fn changing_the_format_keeps_the_same_person_in_the_middle() {
        let (picture, vertical) = WIDE_IN_VERTICAL;
        let framed = Transform {
            x: Animated::Fixed(0.632),
            ..Transform::default()
        };
        let square = reframed(&framed, picture, vertical, (1080, 1080)).unwrap();
        assert_eq!(square.x, Animated::Fixed(0.632 * 1.777_777_8 / 3.160_493_9));
        let wide = reframed(&framed, picture, vertical, (1920, 1080)).unwrap();
        assert_eq!(wide.x, Animated::Fixed(0.0));
        let small = Transform {
            scale: Animated::Fixed(0.4),
            ..framed
        };
        assert!(reframed(&small, picture, vertical, (1080, 1080)).is_none());
    }

    #[test]
    fn nothing_is_changed_without_faces() {
        assert!(follow(&times(3), &vec![Vec::new(); 3], shown()).is_none());
    }
}
