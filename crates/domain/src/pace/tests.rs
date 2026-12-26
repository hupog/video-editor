use super::*;
use crate::ids::{AssetId, ClipId, TrackId};
use crate::timeline::{Mask, MaskShape, Track, TrackKind, validate_tracks};
use proptest::prelude::*;

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn clip(length: i64) -> Clip {
    let content = Content::Asset {
        asset_id: AssetId::generate(),
        source_start: ms(20_000),
        speed: Speed::NORMAL,
    };
    Clip::new(ClipId::generate(), ms(5000), ms(length), content)
}

fn point(at: i64, rate: f32, easing: Easing) -> RatePoint {
    RatePoint {
        at: ms(at),
        rate,
        easing,
    }
}

fn with_ramp(mut clip: Clip, points: &[RatePoint]) -> Clip {
    let ramp = clip.ramped(points);
    let pace = Pace {
        ramp,
        ..clip.pace.clone()
    };
    clip.change_pace(clip.speed().unwrap(), pace).unwrap();
    clip
}

fn near(left: TimeCode, right: TimeCode) -> bool {
    (left - right).ticks().abs() <= 40
}

#[test]
fn a_ramp_keeps_the_source_and_changes_the_length() {
    let before = clip(4000);
    let ramped = with_ramp(
        before.clone(),
        &[
            point(1000, 1.0, Easing::Linear),
            point(3000, 3.0, Easing::Hold),
        ],
    );
    assert_eq!(ramped.duration.as_millis(), 1000 + 1000 + 333);
    let (old, new) = (
        before.source_range().unwrap(),
        ramped.source_range().unwrap(),
    );
    assert_eq!(old.start(), new.start());
    assert!(near(old.end(), new.end()));
    assert_eq!(ramped.source_at(ms(1000)).unwrap(), ms(21_000));
    assert!(near(ramped.source_at(ms(2000)).unwrap(), ms(23_000)));
}

#[test]
fn changing_one_point_keeps_the_others_on_their_picture() {
    let ramped = with_ramp(
        clip(4000),
        &[
            point(1000, 1.0, Easing::Smooth),
            point(3000, 2.0, Easing::Smooth),
        ],
    );
    let places: Vec<_> = ramped
        .rate_points()
        .iter()
        .map(|point| ramped.source_at(point.at).unwrap())
        .collect();
    let mut points = ramped.rate_points();
    points[0].rate = 0.5;
    let changed = with_ramp(ramped, &points);
    for (point, place) in changed.rate_points().iter().zip(places) {
        assert!(near(changed.source_at(point.at).unwrap(), place));
    }
}

#[test]
fn playing_backwards_shows_the_frames_in_the_opposite_order() {
    let mut turned = clip(4000);
    let pace = turned.paced(Direction::Backward);
    turned.change_pace(Speed::NORMAL, pace).unwrap();
    let frame = ms(40);
    assert_eq!(turned.shown_at(TimeCode::ZERO, frame), Some(ms(23_960)));
    assert_eq!(turned.shown_at(ms(3960), frame), Some(ms(20_000)));
    assert_eq!(turned.source_range(), clip(4000).source_range());
    turned.trim_start(ms(1000));
    assert_eq!(turned.shown_at(TimeCode::ZERO, frame), Some(ms(22_960)));
    turned.trim_end(ms(-1000));
    assert_eq!(turned.source_range().unwrap().start(), ms(21_000));
    turned.trim_end(ms(500));
    assert_eq!(turned.source_range().unwrap().start(), ms(20_500));
}

#[test]
fn a_saved_speed_that_would_read_hours_in_an_instant_is_refused() {
    let opened = |speed| {
        let mut fast = clip(1000);
        fast.content = Content::Asset {
            asset_id: AssetId::generate(),
            source_start: TimeCode::ZERO,
            speed,
        };
        let mut track = Track::new(TrackId::generate(), TrackKind::Audio, "A1");
        track.clips.push(fast);
        validate_tracks(&[track]).is_ok()
    };
    for (num, den, is_possible) in [
        (1000, 1, true),
        (1, 1000, true),
        (4_000_000_000, 3_999_999_999, true),
        (1001, 1, false),
        (u32::MAX, 1, false),
        (1, u32::MAX, false),
    ] {
        let speed = Speed::new(num, den).unwrap();
        assert_eq!(opened(speed), is_possible, "{num}/{den}");
    }
}

#[test]
fn a_ramp_with_an_impossible_speed_is_not_valid() {
    let pace = |rate| Pace {
        ramp: Some(Animated::Fixed(rate)),
        ..Pace::default()
    };
    assert!(pace(0.5).is_valid());
    assert!(!pace(0.0).is_valid());
    assert!(!pace(-1.0).is_valid());
    assert!(!pace(f32::NAN).is_valid());
}

#[test]
fn the_area_of_a_curve_is_the_sum_of_its_heights() {
    let shaped = Easing::Custom(Handles {
        x1: 20,
        y1: 70,
        x2: 60,
        y2: 90,
    });
    for easing in [Easing::Smooth, Easing::EaseIn, Easing::EaseOut, shaped] {
        for progress in [0.25_f32, 0.6, 1.0] {
            let step = progress / 2000.0;
            let sum: f32 = (0..2000_u16)
                .map(|index| easing.ease((f32::from(index) + 0.5) * step) * step)
                .sum();
            let found = area(easing, f64::from(progress));
            assert!(
                (found - f64::from(sum)).abs() < 1e-3,
                "{easing:?} {progress}"
            );
        }
    }
}

#[test]
fn a_ramp_refuses_a_curve_that_leaves_its_two_speeds() {
    let ramp = |y1| {
        let handles = Handles {
            x1: 30,
            y1,
            x2: 70,
            y2: 100,
        };
        Pace {
            ramp: Some(Animated::Keyframes(
                [(0, 1.0), (1000, 2.0)]
                    .map(|(at, value)| Keyframe {
                        at: ms(at),
                        value,
                        easing: Easing::Custom(handles),
                    })
                    .to_vec(),
            )),
            ..Pace::default()
        }
    };
    assert!(ramp(0).is_valid());
    assert!(!ramp(-40).is_valid());
}

fn any_easing() -> impl Strategy<Value = Easing> {
    prop_oneof![
        Just(Easing::Linear),
        Just(Easing::Hold),
        Just(Easing::Smooth),
        Just(Easing::EaseIn),
        Just(Easing::EaseOut),
        (0_i16..=100, 0_i16..=100, 0_i16..=100, 0_i16..=100)
            .prop_map(|(x1, y1, x2, y2)| Easing::Custom(Handles { x1, y1, x2, y2 }))
    ]
}

fn any_points() -> impl Strategy<Value = Vec<RatePoint>> {
    prop::collection::vec((0_i64..8000, 0.1_f32..10.0, any_easing()), 1..5).prop_map(|points| {
        points
            .into_iter()
            .map(|(at, rate, easing)| point(at, rate, easing))
            .collect()
    })
}

fn any_direction() -> impl Strategy<Value = Direction> {
    prop_oneof![Just(Direction::Forward), Just(Direction::Backward)]
}

fn any_paced() -> impl Strategy<Value = Clip> {
    (any_points(), any_direction(), 1_u32..5, 1_u32..5).prop_map(|(points, direction, num, den)| {
        let mut clip = clip(8000);
        clip.mask = Some(Mask {
            shape: MaskShape::Ellipse,
            x: Animated::Keyframes(
                [(0, 0.0), (3000, 0.9), (8000, 0.2)]
                    .map(|(at, value)| Keyframe {
                        at: ms(at),
                        value,
                        easing: Easing::Linear,
                    })
                    .to_vec(),
            ),
            y: Animated::Fixed(0.5),
            width: Animated::Fixed(0.5),
            height: Animated::Fixed(0.5),
            feather: 0.0,
            inverted: false,
            follows: false,
        });
        clip.change_speed(Speed::new(num, den).unwrap()).unwrap();
        let mut clip = with_ramp(clip, &points);
        let pace = clip.paced(direction);
        clip.change_pace(clip.speed().unwrap(), pace).unwrap();
        clip
    })
}

proptest! {
    #[test]
    fn any_speed_keeps_the_span_of_the_source(clip in any_paced()) {
        let range = clip.source_range().unwrap();
        prop_assert_eq!(range.start(), ms(20_000));
        prop_assert!((range.end() - ms(28_000)).ticks().abs() < 700_000);
    }

    #[test]
    fn the_source_and_the_shown_moment_are_inverse(clip in any_paced(), part in 0.0_f64..1.0) {
        let at = ticks_of(clip.duration.as_seconds() * part);
        let source = clip.source_at(at).unwrap();
        let back = clip.elapsed_at(source).unwrap();
        prop_assert!((clip.source_at(back).unwrap() - source).ticks().abs() <= 40);
    }

    #[test]
    fn cutting_a_paced_clip_shows_the_same_source(clip in any_paced(), cut in 0.05_f64..0.95, part in 0.0_f64..1.0) {
        let at = ticks_of(clip.duration.as_seconds() * cut);
        let (mut left, mut right) = (clip.clone(), clip.clone());
        left.trim_end(at - clip.duration);
        right.trim_start(at);
        let shown = ticks_of(clip.duration.as_seconds() * part);
        let piece = if shown < at {
            left.source_at(shown)
        } else {
            right.source_at(shown - at)
        };
        prop_assert!((piece.unwrap() - clip.source_at(shown).unwrap()).ticks().abs() <= 60);
    }

    #[test]
    fn keyframes_stay_on_their_picture(clip in any_paced(), part in 0.0_f64..1.0) {
        let at = ticks_of(clip.duration.as_seconds() * part);
        let source = clip.source_at(at).unwrap() - ms(20_000);
        let shown = clip.mask.as_ref().unwrap().x.sample(at);
        let first = clip.mask.as_ref().unwrap().x.sample(TimeCode::ZERO);
        prop_assert!((0.0..=0.9).contains(&shown));
        let expected_first = if clip.pace.direction == Direction::Backward { 0.2 } else { 0.0 };
        prop_assert!((first - expected_first).abs() < 0.001);
        if (source - ms(3000)).ticks().abs() < 700_000 {
            prop_assert!(shown > 0.85);
        }
    }

    #[test]
    fn turning_twice_gives_the_same_clip(clip in any_paced(), part in 0.0_f64..1.0) {
        let mut twice = clip.clone();
        for direction in [Direction::Still, twice.pace.direction] {
            let other = if direction == Direction::Still { clip.turned().pace.direction } else { direction };
            let pace = twice.paced(other);
            twice.change_pace(twice.speed().unwrap(), pace).unwrap();
        }
        let at = ticks_of(clip.duration.as_seconds() * part);
        let gap = twice.source_at(at).unwrap() - clip.source_at(at).unwrap();
        prop_assert!(gap.ticks().abs() < 100_000, "{:?}", gap);
    }
}
