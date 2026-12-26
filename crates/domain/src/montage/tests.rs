use super::*;
use crate::edit::tests::{
    AUDIO, CAPTIONS, VIDEO, any_command, assets, clip_id, footage, layout, linked, sample, seconds,
};
use crate::edit::{Placement, apply};
use crate::history::{History, Revision};
use crate::ids::{AssetId, GroupId, MarkerId};
use crate::pace::RatePoint;
use crate::timeline::{Marker, Tint, TrackState};
use crate::{Animated, Easing, Violation};
use proptest::prelude::*;
use uuid::Uuid;

fn edited(commands: &[EditCommand]) -> Result<Timeline, EditError> {
    apply(&sample(), commands, &assets())
}

fn locked(track: TrackId) -> EditCommand {
    EditCommand::SetTrackState {
        id: track,
        state: TrackState {
            locked: true,
            ..TrackState::default()
        },
    }
}

fn remove(clip: u128) -> EditCommand {
    EditCommand::RemoveClips {
        clips: vec![clip_id(clip)],
        ripple: false,
    }
}

fn backwards(clip: u128) -> EditCommand {
    EditCommand::SetPace {
        clip: clip_id(clip),
        speed: Speed::NORMAL,
        pace: Pace {
            direction: Direction::Backward,
            ..Pace::default()
        },
        ripple: true,
    }
}

#[test]
fn a_frozen_moment_is_held_and_everything_after_it_moves() {
    let after = edited(&[EditCommand::Freeze {
        clip: clip_id(1),
        at: seconds(14),
        duration: seconds(3),
    }])
    .unwrap();
    assert_eq!(
        layout(&after, VIDEO),
        [(0, 10), (10, 14), (14, 17), (17, 23), (23, 33)]
    );
    assert_eq!(
        layout(&after, AUDIO),
        [(0, 10), (10, 14), (17, 23), (23, 33)]
    );
    assert_eq!(
        layout(&after, CAPTIONS),
        [(0, 10), (10, 14), (17, 23), (23, 33)]
    );
    let clips = &after.track(VIDEO).unwrap().clips;
    assert_eq!(clips[2].pace.direction, Direction::Still);
    for millis in [0, 1500, 2999] {
        assert_eq!(
            clips[2].source_at(TimeCode::from_millis(millis)),
            Some(seconds(34))
        );
    }
    assert_eq!(clips[3].source_at(TimeCode::ZERO), Some(seconds(34)));
    assert_eq!(clips[1].link, after.track(AUDIO).unwrap().clips[1].link);
}

#[test]
fn a_clip_can_be_frozen_from_its_first_frame_but_not_a_sound() {
    let freeze = |clip, at| EditCommand::Freeze {
        clip: clip_id(clip),
        at: seconds(at),
        duration: seconds(2),
    };
    let after = edited(&[freeze(1, 10)]).unwrap();
    assert_eq!(
        layout(&after, VIDEO),
        [(0, 10), (10, 12), (12, 22), (22, 32)]
    );
    assert_eq!(edited(&[freeze(11, 12)]), Err(EditError::NotApplicable));
    assert_eq!(edited(&[freeze(1, 20)]), Err(EditError::CutOutsideClip));
}

#[test]
fn lifting_leaves_the_place_empty_and_extracting_closes_it() {
    let clear = |ripple| EditCommand::ClearRange {
        start: seconds(5),
        end: seconds(12),
        ripple,
    };
    let lifted = edited(&[clear(false)]).unwrap();
    let extracted = edited(&[clear(true)]).unwrap();
    for track in [VIDEO, AUDIO, CAPTIONS] {
        assert_eq!(layout(&lifted, track), [(0, 5), (12, 20), (20, 30)]);
        assert_eq!(layout(&extracted, track), [(0, 5), (5, 13), (13, 23)]);
    }
    let kept = edited(&[locked(AUDIO), clear(true)]).unwrap();
    assert_eq!(
        kept.track(AUDIO).unwrap().clips,
        sample().track(AUDIO).unwrap().clips
    );
    let empty = EditCommand::ClearRange {
        start: seconds(5),
        end: seconds(5),
        ripple: false,
    };
    assert_eq!(edited(&[empty]), Err(EditError::EmptyRange));
}

#[test]
fn closing_every_gap_joins_the_clips() {
    let commands = [remove(1), EditCommand::CloseGaps { track: None }];
    let after = edited(&commands).unwrap();
    assert_eq!(layout(&after, VIDEO), [(0, 10), (10, 20)]);
    assert_eq!(layout(&after, AUDIO), [(0, 10), (10, 20)]);
    assert_eq!(
        edited(&[EditCommand::CloseGaps { track: None }]),
        Err(EditError::NoGap)
    );
}

#[test]
fn closing_the_gaps_of_a_track_skips_those_covered_by_others() {
    let (long, next) = (footage(40, 8, 5, 0), footage(41, 21, 2, 0));
    let upper = TrackId::from_uuid(Uuid::from_u128(77));
    let commands = [
        EditCommand::AddTrack {
            id: upper,
            kind: TrackKind::Video,
            name: "V2".into(),
            index: 9,
        },
        remove(1),
        EditCommand::AddClips {
            clips: vec![(upper, long), (upper, next)],
            placement: Placement::Strict,
        },
        EditCommand::CloseGaps { track: Some(VIDEO) },
    ];
    assert_eq!(edited(&commands), Err(EditError::NoGap));
    let open = [remove(1), EditCommand::CloseGaps { track: Some(VIDEO) }];
    assert_eq!(layout(&edited(&open).unwrap(), VIDEO), [(0, 10), (10, 20)]);
}

#[test]
fn a_replaced_clip_keeps_its_place_and_settings() {
    let replace = |source| EditCommand::SetSource {
        clip: clip_id(1),
        asset: AssetId::from_uuid(Uuid::from_u128(1)),
        source_start: seconds(source),
    };
    let after = edited(&[replace(50)]).unwrap();
    let (before, found) = (sample(), after.clip(clip_id(1)).unwrap().1);
    let old = before.clip(clip_id(1)).unwrap().1;
    assert_eq!(
        (found.start, found.duration, found.link),
        (old.start, old.duration, old.link)
    );
    assert_eq!(found.source_at(TimeCode::ZERO), Some(seconds(50)));
    assert_eq!(
        edited(&[replace(95)]),
        Err(EditError::Violation(Violation::OutsideSource(clip_id(1))))
    );
}

#[test]
fn a_group_moves_together() {
    let group = EditCommand::SetGroup {
        clips: vec![clip_id(1), clip_id(2)],
        group: Some(GroupId::generate()),
    };
    let moved = EditCommand::Move {
        clips: vec![clip_id(2)],
        delta: seconds(4),
        track: None,
        placement: Placement::Strict,
    };
    let after = edited(&[group, moved]).unwrap();
    assert_eq!(layout(&after, VIDEO), [(0, 10), (14, 24), (24, 34)]);
    assert_eq!(layout(&after, AUDIO), [(0, 10), (14, 24), (24, 34)]);
}

#[test]
fn backwards_mirrors_the_words_over_their_sound() {
    let after = edited(&[backwards(1)]).unwrap();
    let clip = after.clip(clip_id(1)).unwrap().1;
    let sound = after.clip(clip_id(11)).unwrap().1;
    assert_eq!(clip.source_at(TimeCode::ZERO), Some(seconds(40)));
    assert_eq!(sound.source_at(seconds(10)), Some(seconds(30)));
    assert_eq!(layout(&after, CAPTIONS), [(0, 10), (10, 20), (20, 30)]);
}

#[test]
fn a_frozen_clip_has_no_speed_and_uneven_links_are_refused() {
    let freeze = EditCommand::Freeze {
        clip: clip_id(0),
        at: TimeCode::ZERO,
        duration: seconds(2),
    };
    let frozen = edited(&[freeze]).unwrap();
    let still = frozen.track(VIDEO).unwrap().clips[0].id;
    let faster = EditCommand::SetSpeed {
        clip: still,
        speed: Speed::new(2, 1).unwrap(),
        ripple: true,
    };
    assert_eq!(
        apply(&frozen, &[faster], &assets()),
        Err(EditError::NotApplicable)
    );
    let add = EditCommand::AddClips {
        clips: vec![(VIDEO, linked(footage(50, 40, 5, 0), 50))],
        placement: Placement::Strict,
    };
    assert_eq!(edited(&[add, backwards(0)]), Err(EditError::UnevenLink));
}

#[test]
fn a_version_comes_back_as_one_step() {
    let original = sample();
    let mut history = History::new(original.clone(), Revision(0));
    history.apply(&[remove(1)], &assets()).unwrap();
    let changed = history.timeline().clone();
    let restore = EditCommand::Restore {
        timeline: Box::new(original.clone()),
    };
    history.apply(&[restore], &assets()).unwrap();
    assert_eq!(**history.timeline(), original);
    assert!(history.undo());
    assert_eq!(history.timeline(), &changed);
}

#[test]
fn a_marker_can_be_renamed_and_an_old_one_still_loads() {
    let id = MarkerId::from_uuid(Uuid::from_u128(5));
    let marker = Marker {
        id,
        at: seconds(3),
        label: "a".into(),
        note: String::new(),
        tint: None,
    };
    let changed = Marker {
        label: "Entrada".into(),
        note: "cortar aquí".into(),
        tint: Some(Tint::Green),
        ..marker.clone()
    };
    let add = EditCommand::AddMarker {
        marker: marker.clone(),
    };
    for at in [seconds(-1), seconds(25 * 3600)] {
        let marker = Marker {
            at,
            ..marker.clone()
        };
        let away = EditCommand::SetMarker { marker };
        assert_eq!(edited(&[add.clone(), away]), Err(EditError::MarkerOutside));
    }
    let set = EditCommand::SetMarker {
        marker: changed.clone(),
    };
    assert_eq!(edited(&[add, set.clone()]).unwrap().markers(), [changed]);
    assert_eq!(edited(&[set]), Err(EditError::UnknownMarker(id)));
    let old = format!(r#"{{"id":"{id}","at":0,"label":"x"}}"#);
    assert_eq!(serde_json::from_str::<Marker>(&old).unwrap().tint, None);
}

fn any_clip() -> impl Strategy<Value = ClipId> {
    prop_oneof![0_u128..3, 10_u128..13].prop_map(clip_id)
}

fn any_time() -> impl Strategy<Value = TimeCode> {
    (0_i64..35_000).prop_map(TimeCode::from_millis)
}

fn any_pace() -> impl Strategy<Value = EditCommand> {
    let backward = prop_oneof![Just(Direction::Forward), Just(Direction::Backward)];
    let rates = prop::option::of((0.1_f32..9.0, 0.1_f32..9.0, 0_i64..9000));
    (any_clip(), backward, rates, 1_u32..4, any::<bool>()).prop_map(
        |(clip, direction, rates, num, ripple)| {
            let ramp = rates.and_then(|(first, second, at)| {
                let point = |at, rate| RatePoint {
                    at: TimeCode::from_millis(at),
                    rate,
                    easing: Easing::Smooth,
                };
                footage(0, 0, 10, 0).ramped(&[point(0, first), point(at + 1, second)])
            });
            EditCommand::SetPace {
                clip,
                speed: Speed::new(num, 2).unwrap(),
                pace: Pace {
                    direction,
                    ramp,
                    keep_pitch: ripple,
                },
                ripple,
            }
        },
    )
}

fn any_montage() -> impl Strategy<Value = EditCommand> {
    let group = prop::option::of(Just(GroupId::from_uuid(Uuid::from_u128(600))));
    prop_oneof![
        any_command(),
        any_pace(),
        (any_clip(), any_time(), 1_i64..4).prop_map(|(clip, at, length)| EditCommand::Freeze {
            clip,
            at,
            duration: seconds(length),
        }),
        (any_time(), any_time(), any::<bool>()).prop_map(|(a, b, ripple)| {
            EditCommand::ClearRange {
                start: a.min(b),
                end: a.max(b),
                ripple,
            }
        }),
        Just(EditCommand::CloseGaps { track: None }),
        Just(EditCommand::CloseGaps { track: Some(VIDEO) }),
        (any_clip(), 0_i64..100).prop_map(|(clip, from)| EditCommand::SetSource {
            clip,
            asset: AssetId::from_uuid(Uuid::from_u128(1)),
            source_start: seconds(from),
        }),
        (any_clip(), any_clip(), group).prop_map(|(a, b, group)| EditCommand::SetGroup {
            clips: vec![a, b],
            group,
        }),
        any_clip().prop_map(|clip| EditCommand::SetClipName {
            clip,
            name: Some("Entrada".into()),
        }),
        any_clip().prop_map(|clip| EditCommand::SetClipTint {
            clips: vec![clip],
            tint: Some(Tint::Blue),
        }),
        any_time().prop_map(|at| EditCommand::AddMarker {
            marker: Marker {
                id: MarkerId::from_uuid(Uuid::from_u128(5)),
                at,
                label: String::new(),
                note: "nota".into(),
                tint: Some(Tint::Red),
            },
        }),
        any_time().prop_map(|at| EditCommand::SetMarker {
            marker: Marker {
                id: MarkerId::from_uuid(Uuid::from_u128(5)),
                at,
                label: "otra".into(),
                note: String::new(),
                tint: None,
            },
        }),
        Just(EditCommand::Restore {
            timeline: Box::new(sample()),
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    #[test]
    fn every_montage_command_is_one_step_that_comes_back(commands in prop::collection::vec(any_montage(), 1..20)) {
        let original = sample();
        let mut history = History::new(original.clone(), Revision(0));
        let mut states = vec![original];
        for command in commands {
            if matches!(history.apply(&[command], &assets()), Ok(Some(_))) {
                prop_assert_eq!(history.timeline().validate(&assets()), Ok(()));
                states.push((**history.timeline()).clone());
            }
        }
        for expected in states.iter().rev().skip(1) {
            prop_assert!(history.undo());
            prop_assert_eq!(&**history.timeline(), expected);
        }
        prop_assert!(!history.undo());
        for expected in states.iter().skip(1) {
            prop_assert!(history.redo());
            prop_assert_eq!(&**history.timeline(), expected);
        }
    }

    #[test]
    fn a_locked_track_never_changes(commands in prop::collection::vec(any_montage(), 1..15)) {
        let start = apply(&sample(), &[locked(AUDIO)], &assets()).unwrap();
        let mut timeline = start.clone();
        for command in commands {
            if matches!(command, EditCommand::Restore { .. }) {
                continue;
            }
            timeline = apply(&timeline, &[command], &assets()).unwrap_or(timeline);
            prop_assert_eq!(timeline.track(AUDIO), start.track(AUDIO));
        }
    }

    #[test]
    fn a_montage_survives_serialization(commands in prop::collection::vec(any_montage(), 0..10)) {
        let mut timeline = sample();
        for command in commands {
            timeline = apply(&timeline, &[command], &assets()).unwrap_or(timeline);
        }
        let json = serde_json::to_string(&timeline).unwrap();
        prop_assert_eq!(serde_json::from_str::<Timeline>(&json).unwrap(), timeline);
    }
}

#[test]
fn a_ramp_reaches_the_captions_and_the_linked_sound() {
    let ramp = Animated::Fixed(2.0);
    let after = edited(&[EditCommand::SetPace {
        clip: clip_id(1),
        speed: Speed::NORMAL,
        pace: Pace {
            ramp: Some(ramp),
            ..Pace::default()
        },
        ripple: true,
    }])
    .unwrap();
    for track in [VIDEO, AUDIO, CAPTIONS] {
        assert_eq!(layout(&after, track), [(0, 10), (10, 15), (15, 25)]);
    }
}
