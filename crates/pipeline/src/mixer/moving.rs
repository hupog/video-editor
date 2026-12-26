use super::tests::{Studio, asset, clip, talk, worst};
use crate::exporter::common::{flashing_source, ms};
use crate::painter::Painter;
use domain::{
    Animated, Asset, Clip, Content, Direction, Easing, EditCommand, Pace, Placement, RatePoint,
    Speed, TimeCode, TrackId, TrackKind, TrackState,
};
use render::headless_gpu;
use std::path::Path;

const SECOND: usize = 48_000;

fn spoken() -> (Studio, Asset) {
    let (studio, mut assets) = Studio::new(|folder| vec![talk(folder, 48_000, 2, 30)]);
    (studio, assets.remove(0))
}

fn paced(clip: &Clip, speed: (u32, u32), pace: Pace) -> EditCommand {
    EditCommand::SetPace {
        clip: clip.id,
        speed: Speed::new(speed.0, speed.1).unwrap(),
        pace,
        ripple: true,
    }
}

fn ramp(clip: &Clip) -> Option<Animated> {
    let point = |at, rate| RatePoint {
        at: ms(at),
        rate,
        easing: Easing::Smooth,
    };
    clip.ramped(&[point(1000, 1.0), point(3000, 2.5), point(6000, 0.5)])
}

fn backward() -> Pace {
    Pace {
        direction: Direction::Backward,
        ..Pace::default()
    }
}

#[test]
fn a_clip_played_backwards_is_the_same_sound_turned_round() {
    let (mut studio, asset) = spoken();
    let own = clip(&asset, 0, 7000, 1234, (1, 1));
    studio.track(TrackState::default(), vec![own.clone()]);
    let forwards = studio.whole();
    studio.edit(&[paced(&own, (1, 1), backward())]);
    let mut turned = studio.windowed(0);
    turned.reverse();
    assert!(worst(&forwards, &turned) < 1e-4);
    let nested = studio.nest(&[own.id]);
    studio.edit(&[paced(&nested, (1, 1), backward())]);
    assert!(worst(&forwards, &studio.windowed(0)) < 1e-4);
}

#[test]
fn a_paced_clip_sounds_the_same_from_any_block() {
    for (speed, direction) in [
        ((1, 1), Direction::Forward),
        ((3, 2), Direction::Backward),
        ((1, 2), Direction::Forward),
    ] {
        let (mut studio, asset) = spoken();
        let own = clip(&asset, 500, 9000, 2000, (1, 1));
        studio.track(TrackState::default(), vec![own.clone()]);
        let pace = Pace {
            direction,
            ramp: ramp(&own),
            keep_pitch: false,
        };
        studio.edit(&[paced(&own, speed, pace)]);
        let whole = studio.windowed(0);
        for block in [2, 9, 17] {
            let late = studio.windowed(block);
            let from = whole.len() - late.len();
            assert!(worst(&whole[from..], &late) < 1e-4, "{speed:?} {block}");
        }
    }
}

fn beeps(sound: &[[f32; 2]]) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    let mut quiet = SECOND;
    for (frame, sample) in sound.iter().enumerate() {
        if sample[0].abs() > 0.2 {
            if quiet > 3000 {
                found.push(frame);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    found
}

#[test]
fn a_ramp_moves_the_beeps_with_the_picture_with_and_without_pitch() {
    for keep_pitch in [false, true] {
        let (mut studio, assets) = Studio::new(|folder| vec![asset(&flashing_source(folder, 10))]);
        let own = clip(&assets[0], 0, 9500, 500, (1, 1));
        studio.track(TrackState::default(), vec![own.clone()]);
        let pace = Pace {
            ramp: ramp(&own),
            keep_pitch,
            ..Pace::default()
        };
        studio.edit(&[paced(&own, (1, 1), pace)]);
        let changed = studio.timeline.clip(own.id).unwrap().1.clone();
        let heard = beeps(&studio.windowed(0));
        assert_eq!(heard.len(), 9, "{heard:?}");
        for (second, frame) in (1..).zip(heard) {
            let expected = changed.elapsed_at(ms(second * 1000)).unwrap();
            let shown = TimeCode::from_millis(i64::try_from(frame / 48).unwrap());
            let gap = (shown - expected).as_millis().abs();
            assert!(gap <= 25, "second {second}: {gap} ms, pitch {keep_pitch}");
        }
    }
}

#[test]
fn a_kept_pitch_has_the_same_tone_at_another_speed() {
    let (mut studio, assets) = Studio::new(|folder| {
        let samples: Vec<_> = (0..SECOND * 6)
            .map(|frame| {
                if frame / 120 % 2 == 0 {
                    9000_i16
                } else {
                    -9000
                }
            })
            .collect();
        vec![super::tests::recorded(
            folder, "tone.wav", 48_000, 1, &samples,
        )]
    });
    let own = clip(&assets[0], 0, 6000, 0, (1, 1));
    studio.track(TrackState::default(), vec![own.clone()]);
    let crossings = |sound: &[[f32; 2]]| {
        let pairs = sound[SECOND / 2..SECOND * 3 / 2].windows(2);
        pairs
            .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
            .count()
    };
    for (speed, keep_pitch, expected) in [
        ((3, 2), true, 200),
        ((3, 2), false, 300),
        ((2, 3), true, 200),
    ] {
        let pace = Pace {
            keep_pitch,
            ..Pace::default()
        };
        studio.edit(&[paced(&own, speed, pace)]);
        let heard = crossings(&studio.windowed(0));
        assert!(heard.abs_diff(expected) <= 4, "{speed:?}: {heard}");
    }
}

#[test]
fn backwards_and_frozen_pictures_are_the_expected_frames() {
    let (mut studio, assets) = Studio::new(|folder| vec![asset(&flashing_source(folder, 3))]);
    let track = TrackId::generate();
    let own = clip(&assets[0], 0, 2000, 500, (1, 1));
    studio.edit(&[
        EditCommand::AddTrack {
            id: track,
            kind: TrackKind::Video,
            name: "V1".into(),
            index: 0,
        },
        EditCommand::AddClips {
            clips: vec![(track, own.clone())],
            placement: Placement::Strict,
        },
    ]);
    let mut painter = Painter::new(headless_gpu().unwrap(), (320, 180), Path::new(""));
    let mut levels = |studio: &Studio, count: i64| -> Vec<u8> {
        let rate = studio.timeline.canvas().frame_rate;
        (0..count)
            .map(|frame| {
                let at = rate.time_of_frame(frame);
                let shown = painter.render(&studio.timeline, &studio.assets, at);
                let luma = shown.unwrap().luma;
                luma[luma.len() / 2]
            })
            .collect()
    };
    let forwards = levels(&studio, 60);
    assert!(forwards[15] > 150 && forwards[20] < 60);
    studio.edit(&[paced(&own, (1, 1), backward())]);
    let mut turned = levels(&studio, 60);
    turned.reverse();
    assert_eq!(forwards, turned);
    studio.edit(&[paced(&own, (1, 1), Pace::default())]);
    studio.edit(&[EditCommand::Freeze {
        clip: own.id,
        at: ms(500),
        duration: ms(1000),
    }]);
    let frozen = levels(&studio, 90);
    assert_eq!(frozen[..15], forwards[..15]);
    assert!(frozen[15..45].iter().all(|level| *level == forwards[15]));
    assert_eq!(frozen[45..], forwards[15..]);
    assert!(matches!(own.content, Content::Asset { .. }));
}
