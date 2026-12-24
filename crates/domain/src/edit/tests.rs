use super::*;
use crate::history::{History, Revision};
use crate::ids::{AssetId, SequenceId};
use crate::timeline::AssetFacts;
use proptest::prelude::*;
use uuid::Uuid;

const ASSET: AssetId = AssetId::from_uuid(Uuid::from_u128(1));
const VIDEO: TrackId = TrackId::from_uuid(Uuid::from_u128(10));
const AUDIO: TrackId = TrackId::from_uuid(Uuid::from_u128(11));
const CAPTIONS: TrackId = TrackId::from_uuid(Uuid::from_u128(12));

fn seconds(value: i64) -> TimeCode {
    TimeCode::from_millis(value * 1000)
}

fn clip_id(value: u128) -> ClipId {
    ClipId::from_uuid(Uuid::from_u128(100 + value))
}

fn assets() -> AssetCatalog {
    let facts = AssetFacts {
        duration: Some(seconds(100)),
        has_video: true,
        has_audio: true,
    };
    AssetCatalog::from([(ASSET, facts)])
}

fn footage(id: u128, start: i64, length: i64, source: i64) -> Clip {
    let content = Content::Asset {
        asset_id: ASSET,
        source_start: seconds(source),
        speed: Speed::NORMAL,
    };
    Clip::new(clip_id(id), seconds(start), seconds(length), content)
}

fn caption(id: u128, start: i64, length: i64) -> Clip {
    let content = Content::Caption {
        words: vec![Word {
            text: "hola".into(),
            start: TimeCode::ZERO,
            end: seconds(length),
        }],
        style: StyleId::new("block"),
    };
    Clip::new(clip_id(id), seconds(start), seconds(length), content)
}

fn linked(mut clip: Clip, link: u128) -> Clip {
    clip.link = Some(LinkId::from_uuid(Uuid::from_u128(link)));
    clip
}

fn sample() -> Timeline {
    let base = Timeline::new(SequenceId::from_uuid(Uuid::from_u128(9)), Canvas::VERTICAL).unwrap();
    let track = |id, kind, index| EditCommand::AddTrack {
        id,
        kind,
        name: String::new(),
        index,
    };
    let mut clips = Vec::new();
    for index in 0..3_u8 {
        let (n, at) = (u128::from(index), i64::from(index) * 10);
        clips.push((VIDEO, linked(footage(n, at, 10, at + 20), 50 + n)));
        clips.push((AUDIO, linked(footage(n + 10, at, 10, at + 20), 50 + n)));
        clips.push((CAPTIONS, caption(n + 20, at, 10)));
    }
    let commands = [
        track(VIDEO, TrackKind::Video, 0),
        track(AUDIO, TrackKind::Audio, 1),
        track(CAPTIONS, TrackKind::Caption, 2),
        EditCommand::AddClips {
            clips,
            placement: Placement::Strict,
        },
    ];
    apply(&base, &commands, &assets()).unwrap()
}

fn edited(command: EditCommand) -> Result<Timeline, EditError> {
    apply(&sample(), &[command], &assets())
}

fn layout(timeline: &Timeline, track: TrackId) -> Vec<(i64, i64)> {
    let clips = &timeline.track(track).unwrap().clips;
    clips
        .iter()
        .map(|clip| (clip.start.as_millis() / 1000, clip.end().as_millis() / 1000))
        .collect()
}

#[test]
fn splitting_cuts_the_linked_audio_too() {
    let result = edited(EditCommand::Split {
        clip: clip_id(1),
        at: seconds(14),
    })
    .unwrap();
    let expected = vec![(0, 10), (10, 14), (14, 20), (20, 30)];
    assert_eq!(layout(&result, VIDEO), expected);
    assert_eq!(layout(&result, AUDIO), expected);
    let right = &result.track(VIDEO).unwrap().clips[2];
    assert_eq!(right.source_range().unwrap().start(), seconds(34));
    assert_eq!(right.link, result.track(AUDIO).unwrap().clips[2].link);
    assert_ne!(right.link, result.track(VIDEO).unwrap().clips[1].link);
}

#[test]
fn ripple_delete_closes_the_gap_and_keeps_captions_in_sync() {
    let result = edited(EditCommand::RemoveClips {
        clips: vec![clip_id(1)],
        ripple: true,
    })
    .unwrap();
    for track in [VIDEO, AUDIO, CAPTIONS] {
        assert_eq!(layout(&result, track), vec![(0, 10), (10, 20)]);
    }
}

#[test]
fn plain_delete_leaves_a_gap() {
    let result = edited(EditCommand::RemoveClips {
        clips: vec![clip_id(1)],
        ripple: false,
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 10), (20, 30)]);
}

#[test]
fn ripple_trim_moves_everything_that_follows() {
    let result = edited(EditCommand::Trim {
        clip: clip_id(0),
        edge: Edge::End,
        delta: seconds(-4),
        mode: TrimMode::Ripple,
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 6), (6, 16), (16, 26)]);
    assert_eq!(layout(&result, CAPTIONS), vec![(0, 6), (6, 16), (16, 26)]);
}

#[test]
fn ripple_trim_of_the_start_keeps_the_clip_in_place() {
    let result = edited(EditCommand::Trim {
        clip: clip_id(1),
        edge: Edge::Start,
        delta: seconds(3),
        mode: TrimMode::Ripple,
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 10), (10, 17), (17, 27)]);
    let clip = &result.track(VIDEO).unwrap().clips[1];
    assert_eq!(clip.source_range().unwrap().start(), seconds(33));
}

#[test]
fn roll_moves_the_cut_without_changing_the_total() {
    let result = edited(EditCommand::Trim {
        clip: clip_id(0),
        edge: Edge::End,
        delta: seconds(2),
        mode: TrimMode::Roll,
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 12), (12, 20), (20, 30)]);
}

#[test]
fn slip_changes_the_source_and_not_the_position() {
    let result = edited(EditCommand::Slip {
        clip: clip_id(1),
        delta: seconds(5),
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), layout(&sample(), VIDEO));
    let clip = &result.track(VIDEO).unwrap().clips[1];
    assert_eq!(clip.source_range().unwrap().start(), seconds(35));
}

#[test]
fn slide_moves_the_clip_and_adjusts_its_neighbours() {
    let result = edited(EditCommand::Slide {
        clip: clip_id(1),
        delta: seconds(3),
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 13), (13, 23), (23, 30)]);
}

#[test]
fn insert_splits_and_pushes_every_unlocked_track() {
    let result = edited(EditCommand::AddClips {
        clips: vec![(VIDEO, footage(7, 5, 2, 0))],
        placement: Placement::Insert,
    })
    .unwrap();
    assert_eq!(
        layout(&result, VIDEO),
        vec![(0, 5), (5, 7), (7, 12), (12, 22), (22, 32)]
    );
    assert_eq!(
        layout(&result, AUDIO),
        vec![(0, 5), (7, 12), (12, 22), (22, 32)]
    );
}

#[test]
fn overwrite_replaces_only_the_covered_part() {
    let result = edited(EditCommand::AddClips {
        clips: vec![(VIDEO, footage(7, 4, 2, 0))],
        placement: Placement::Overwrite,
    })
    .unwrap();
    assert_eq!(
        layout(&result, VIDEO),
        vec![(0, 4), (4, 6), (6, 10), (10, 20), (20, 30)]
    );
    let tail = &result.track(VIDEO).unwrap().clips[2];
    assert_eq!(tail.source_range().unwrap().start(), seconds(26));
}

#[test]
fn moving_onto_another_clip_is_refused_when_strict() {
    let result = edited(EditCommand::Move {
        clips: vec![clip_id(0)],
        delta: seconds(5),
        track: None,
        placement: Placement::Strict,
    });
    assert!(matches!(
        result,
        Err(EditError::Violation(Violation::Overlap { .. }))
    ));
}

#[test]
fn halving_the_speed_with_ripple_pushes_the_rest() {
    let result = edited(EditCommand::SetSpeed {
        clip: clip_id(0),
        speed: Speed::new(1, 2).unwrap(),
        ripple: true,
    })
    .unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 20), (20, 30), (30, 40)]);
}

#[test]
fn closing_a_gap_pulls_the_following_clips() {
    let commands = [
        EditCommand::RemoveClips {
            clips: vec![clip_id(1)],
            ripple: false,
        },
        EditCommand::CloseGap {
            track: VIDEO,
            at: seconds(15),
        },
    ];
    let result = apply(&sample(), &commands, &assets()).unwrap();
    assert_eq!(layout(&result, VIDEO), vec![(0, 10), (10, 20)]);
}

#[test]
fn locked_tracks_are_never_changed() {
    let lock = EditCommand::SetTrackState {
        id: AUDIO,
        state: TrackState {
            locked: true,
            ..TrackState::default()
        },
    };
    let locked = apply(&sample(), &[lock], &assets()).unwrap();
    let removal = EditCommand::RemoveClips {
        clips: vec![clip_id(1)],
        ripple: true,
    };
    assert_eq!(
        apply(&locked, &[removal], &assets()),
        Err(EditError::Locked(AUDIO))
    );
}

#[test]
fn a_clip_cannot_read_beyond_its_source() {
    let result = edited(EditCommand::Trim {
        clip: clip_id(2),
        edge: Edge::End,
        delta: seconds(60),
        mode: TrimMode::Normal,
    });
    assert_eq!(
        result,
        Err(EditError::Violation(Violation::OutsideSource(clip_id(2))))
    );
}

#[test]
fn a_failed_batch_changes_nothing() {
    let mut history = History::new(sample(), Revision(1));
    let commands = [
        EditCommand::SplitAll { at: seconds(5) },
        EditCommand::Split {
            clip: clip_id(77),
            at: seconds(1),
        },
    ];
    assert!(history.apply(&commands, &assets()).is_err());
    assert_eq!(**history.timeline(), sample());
    assert_eq!(history.revision(), Revision(1));
}

fn any_clip() -> impl Strategy<Value = ClipId> {
    prop_oneof![0_u128..3, 10_u128..13, 20_u128..23].prop_map(clip_id)
}

fn any_time() -> impl Strategy<Value = TimeCode> {
    (0_i64..40_000).prop_map(TimeCode::from_millis)
}

fn any_delta() -> impl Strategy<Value = TimeCode> {
    (-9_000_000_000_i64..9_000_000_000).prop_map(TimeCode::from_ticks)
}

fn any_placement() -> impl Strategy<Value = Placement> {
    prop_oneof![
        Just(Placement::Strict),
        Just(Placement::Overwrite),
        Just(Placement::Insert)
    ]
}

fn any_command() -> impl Strategy<Value = EditCommand> {
    let edge = prop_oneof![Just(Edge::Start), Just(Edge::End)];
    let mode = prop_oneof![
        Just(TrimMode::Normal),
        Just(TrimMode::Ripple),
        Just(TrimMode::Roll)
    ];
    prop_oneof![
        (any_clip(), any::<bool>()).prop_map(|(clip, ripple)| EditCommand::RemoveClips {
            clips: vec![clip],
            ripple
        }),
        (any_clip(), any_time()).prop_map(|(clip, at)| EditCommand::Split { clip, at }),
        any_time().prop_map(|at| EditCommand::SplitAll { at }),
        (any_clip(), edge, any_delta(), mode).prop_map(|(clip, edge, delta, mode)| {
            EditCommand::Trim {
                clip,
                edge,
                delta,
                mode,
            }
        }),
        (any_clip(), any_delta(), any_placement()).prop_map(|(clip, delta, placement)| {
            EditCommand::Move {
                clips: vec![clip],
                delta,
                track: None,
                placement,
            }
        }),
        (any_clip(), any_delta()).prop_map(|(clip, delta)| EditCommand::Slip { clip, delta }),
        (any_clip(), any_delta()).prop_map(|(clip, delta)| EditCommand::Slide { clip, delta }),
        (any_clip(), 1_u32..5, 1_u32..5, any::<bool>()).prop_map(|(clip, num, den, ripple)| {
            EditCommand::SetSpeed {
                clip,
                speed: Speed::new(num, den).unwrap(),
                ripple,
            }
        }),
        any_time().prop_map(|at| EditCommand::CloseGap { track: VIDEO, at }),
        (any_time(), any_placement()).prop_map(|(at, placement)| {
            let mut clip = footage(0, 0, 3, 0);
            clip.id = ClipId::from_uuid(Uuid::from_u128(0xABC)).split_at(at.ticks());
            clip.start = at;
            EditCommand::AddClips {
                clips: vec![(VIDEO, clip)],
                placement,
            }
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    #[test]
    fn undoing_everything_restores_the_original(commands in prop::collection::vec(any_command(), 1..25)) {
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
    fn a_timeline_survives_serialization(commands in prop::collection::vec(any_command(), 0..10)) {
        let mut timeline = sample();
        for command in commands {
            timeline = apply(&timeline, &[command], &assets()).unwrap_or(timeline);
        }
        let json = serde_json::to_string(&timeline).unwrap();
        prop_assert_eq!(serde_json::from_str::<Timeline>(&json).unwrap(), timeline);
    }

    #[test]
    fn cutting_never_moves_the_outer_edges(at in 1_i64..7_055_999_999, num in 1_u32..9, den in 1_u32..9) {
        let mut clip = footage(1, 10, 10, 20);
        clip.content = Content::Asset {
            asset_id: ASSET,
            source_start: seconds(20),
            speed: Speed::new(num, den).unwrap(),
        };
        let (start, end) = (clip.start, clip.end());
        let cut = start + TimeCode::from_ticks(at);
        let right = split_clip(&mut clip, cut).unwrap();
        prop_assert_eq!((clip.start, clip.end()), (start, cut));
        prop_assert_eq!((right.start, right.end()), (cut, end));
    }
}
