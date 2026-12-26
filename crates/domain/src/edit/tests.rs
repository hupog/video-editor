use super::*;
use crate::animated::{Animated, Easing, Keyframe};
use crate::effects::{EffectKind, EffectParameter};
use crate::history::{History, Revision};
use crate::ids::{AssetId, SequenceId};
use crate::timeline::{AssetFacts, MaskShape};
use proptest::prelude::*;
use uuid::Uuid;

const ASSET: AssetId = AssetId::from_uuid(Uuid::from_u128(1));
pub(crate) const VIDEO: TrackId = TrackId::from_uuid(Uuid::from_u128(10));
pub(crate) const AUDIO: TrackId = TrackId::from_uuid(Uuid::from_u128(11));
pub(crate) const CAPTIONS: TrackId = TrackId::from_uuid(Uuid::from_u128(12));

pub(crate) fn seconds(value: i64) -> TimeCode {
    TimeCode::from_millis(value * 1000)
}

pub(crate) fn clip_id(value: u128) -> ClipId {
    ClipId::from_uuid(Uuid::from_u128(100 + value))
}

pub(crate) fn assets() -> AssetCatalog {
    let facts = AssetFacts {
        duration: Some(seconds(100)),
        has_video: true,
        has_audio: true,
    };
    AssetCatalog::from([(ASSET, facts)])
}

pub(crate) fn footage(id: u128, start: i64, length: i64, source: i64) -> Clip {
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

pub(crate) fn linked(mut clip: Clip, link: u128) -> Clip {
    clip.link = Some(LinkId::from_uuid(Uuid::from_u128(link)));
    clip
}

pub(crate) fn sample() -> Timeline {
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

pub(crate) fn layout(timeline: &Timeline, track: TrackId) -> Vec<(i64, i64)> {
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
fn a_clip_cannot_end_after_the_longest_edit() {
    let picture = AssetId::from_uuid(Uuid::from_u128(77));
    let still = AssetFacts {
        duration: None,
        has_video: true,
        has_audio: false,
    };
    let add = |length| {
        let content = Content::Asset {
            asset_id: picture,
            source_start: TimeCode::ZERO,
            speed: Speed::NORMAL,
        };
        let clip = Clip::new(ClipId::generate(), TimeCode::ZERO, length, content);
        let track = TrackId::generate();
        let commands = [
            EditCommand::AddTrack {
                id: track,
                kind: TrackKind::Video,
                name: "V".into(),
                index: 0,
            },
            EditCommand::AddClips {
                clips: vec![(track, clip)],
                placement: Placement::Strict,
            },
        ];
        apply(&sample(), &commands, &{
            let mut known = assets();
            known.insert(picture, still);
            known
        })
    };
    assert!(add(seconds(24 * 3600)).is_ok());
    assert!(matches!(
        add(seconds(24 * 3600 + 1)),
        Err(EditError::Violation(Violation::TooLong(_)))
    ));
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

fn captioned() -> Timeline {
    let captions = (0..5_u8)
        .map(|index| {
            let clip = caption(40 + u128::from(index), 2 * i64::from(index), 2);
            (CAPTIONS, clip)
        })
        .collect();
    let commands = [
        EditCommand::RemoveClips {
            clips: vec![clip_id(20)],
            ripple: false,
        },
        EditCommand::AddClips {
            clips: captions,
            placement: Placement::Strict,
        },
    ];
    apply(&sample(), &commands, &assets()).unwrap()
}

fn caption_times(timeline: &Timeline) -> Vec<(ClipId, i64, i64)> {
    let clips = &timeline.track(CAPTIONS).unwrap().clips;
    clips
        .iter()
        .take_while(|clip| clip.id != clip_id(21))
        .map(|clip| (clip.id, clip.start.as_millis(), clip.end().as_millis()))
        .collect()
}

#[test]
fn ripple_trimming_the_start_drops_the_captions_that_were_cut() {
    let trim = EditCommand::Trim {
        clip: clip_id(0),
        edge: Edge::Start,
        delta: seconds(4),
        mode: TrimMode::Ripple,
    };
    let result = apply(&captioned(), &[trim], &assets()).unwrap();
    assert_eq!(
        caption_times(&result),
        [
            (clip_id(42), 0, 2000),
            (clip_id(43), 2000, 4000),
            (clip_id(44), 4000, 6000)
        ]
    );
    assert_eq!(layout(&result, VIDEO), [(0, 6), (6, 16), (16, 26)]);
    assert_eq!(layout(&result, AUDIO), layout(&result, VIDEO));
}

#[test]
fn ripple_extending_the_start_pushes_captions_but_not_a_title_on_the_first_frame() {
    let title = Clip::new(
        clip_id(60),
        seconds(0),
        seconds(1),
        Content::Title {
            title: Title {
                text: "Hola".into(),
                style: StyleId::new("title"),
            },
        },
    );
    let titles = TrackId::from_uuid(Uuid::from_u128(13));
    let commands = [
        EditCommand::AddTrack {
            id: titles,
            kind: TrackKind::Video,
            name: String::new(),
            index: 3,
        },
        EditCommand::AddClips {
            clips: vec![(titles, title)],
            placement: Placement::Strict,
        },
        EditCommand::Trim {
            clip: clip_id(0),
            edge: Edge::Start,
            delta: seconds(-2),
            mode: TrimMode::Ripple,
        },
    ];
    let result = apply(&captioned(), &commands, &assets()).unwrap();
    assert_eq!(layout(&result, VIDEO)[..2], [(0, 12), (12, 22)]);
    assert_eq!(caption_times(&result)[0], (clip_id(40), 2000, 4000));
    assert_eq!(layout(&result, titles), [(0, 1)]);
}

#[test]
fn changing_the_speed_rescales_the_captions_of_the_clip() {
    let faster = EditCommand::SetSpeed {
        clip: clip_id(0),
        speed: Speed::new(2, 1).unwrap(),
        ripple: true,
    };
    let result = apply(&captioned(), &[faster], &assets()).unwrap();
    let times: Vec<_> = caption_times(&result)
        .into_iter()
        .map(|(_, start, end)| (start, end))
        .collect();
    let expected = [
        (0, 1000),
        (1000, 2000),
        (2000, 3000),
        (3000, 4000),
        (4000, 5000),
    ];
    assert_eq!(times, expected);
    assert_eq!(layout(&result, CAPTIONS)[5..], [(5, 15), (15, 25)]);
    let Content::Caption { words, .. } = &result.track(CAPTIONS).unwrap().clips[1].content else {
        panic!("a caption");
    };
    assert_eq!(words[0].end, seconds(1));
}

#[test]
fn covering_the_middle_of_a_clip_unlinks_its_untouched_sound() {
    let mut cover = footage(70, 4, 2, 0);
    cover.link = None;
    let commands = [
        EditCommand::AddClips {
            clips: vec![(VIDEO, cover)],
            placement: Placement::Overwrite,
        },
        EditCommand::RemoveClips {
            clips: vec![clip_id(0)],
            ripple: false,
        },
    ];
    let result = apply(&sample(), &commands, &assets()).unwrap();
    assert_eq!(layout(&result, AUDIO)[0], (0, 10));
    assert_eq!(layout(&result, VIDEO)[..2], [(4, 6), (6, 10)]);
}

#[test]
fn the_same_point_can_be_cut_again() {
    let cut = EditCommand::Split {
        clip: clip_id(2),
        at: seconds(25),
    };
    let right = clip_id(2).split_at(seconds(25).ticks());
    let commands = [
        cut.clone(),
        EditCommand::Move {
            clips: vec![right],
            delta: seconds(20),
            track: None,
            placement: Placement::Strict,
        },
        EditCommand::Trim {
            clip: clip_id(2),
            edge: Edge::End,
            delta: seconds(5),
            mode: TrimMode::Normal,
        },
        cut,
    ];
    let result = apply(&sample(), &commands, &assets()).unwrap();
    assert_eq!(layout(&result, VIDEO)[2..], [(20, 25), (25, 30), (45, 50)]);
    let clips = &result.track(VIDEO).unwrap().clips;
    assert_ne!(clips[3].link, clips[4].link);
    assert_eq!(clips[3].link, result.track(AUDIO).unwrap().clips[3].link);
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

pub(crate) fn any_command() -> impl Strategy<Value = EditCommand> {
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
        (any_time(), any_time()).prop_map(|(start, end)| EditCommand::ClearCaptions {
            start: start.min(end),
            end: start.max(end),
        }),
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
        let right = split_clip(&mut clip, cut, &Used::default()).unwrap();
        prop_assert_eq!((clip.start, clip.end()), (start, cut));
        prop_assert_eq!((right.start, right.end()), (cut, end));
    }
}

#[test]
fn an_old_fixed_mask_still_loads_and_a_moving_one_is_cut_with_its_clip() {
    let saved = r#"{"shape":"ellipse","x":0.5,"y":0.4,"width":0.6,"height":0.3,"feather":0.1,"inverted":true}"#;
    let old: Mask = serde_json::from_str(saved).unwrap();
    assert_eq!(old.x, Animated::Fixed(0.5));
    assert_eq!(old.height, Animated::Fixed(0.3));

    let keyframe = |at, value| Keyframe {
        at: seconds(at),
        value,
        easing: Easing::Linear,
    };
    let masked = |x| EditCommand::SetMask {
        clip: clip_id(0),
        mask: Some(Mask { x, ..old.clone() }),
    };
    let moving = Animated::Keyframes(vec![keyframe(0, 0.0), keyframe(4, 0.8)]);
    let split = EditCommand::Split {
        clip: clip_id(0),
        at: seconds(1),
    };
    let before = apply(&sample(), &[masked(moving.clone())], &assets()).unwrap();
    let after = apply(&before, &[split], &assets()).unwrap();
    let shown = |timeline: &Timeline, at: TimeCode| {
        let clip = timeline.tracks()[0].clip_at(at).unwrap();
        clip.mask.as_ref().unwrap().x.sample(at - clip.start)
    };
    for millis in [0, 500, 1000, 1500, 2500] {
        let at = TimeCode::from_millis(millis);
        assert!((shown(&before, at) - shown(&after, at)).abs() < 1e-4);
    }
    let read: Timeline = serde_json::from_value(serde_json::to_value(&after).unwrap()).unwrap();
    assert_eq!(read, after);
    let outside = Animated::Keyframes(vec![keyframe(0, 5.0)]);
    assert!(apply(&sample(), &[masked(outside)], &assets()).is_err());
}

#[test]
fn a_moving_mask_stays_on_its_picture_when_the_speed_or_the_source_changes() {
    let keyframe = |at, value| Keyframe {
        at: seconds(at),
        value,
        easing: Easing::Linear,
    };
    let clip = clip_id(0);
    let mask = Mask {
        shape: MaskShape::Ellipse,
        x: Animated::Keyframes(vec![keyframe(0, 0.0), keyframe(4, 0.8)]),
        y: Animated::Fixed(0.5),
        width: Animated::Fixed(0.2),
        height: Animated::Fixed(0.2),
        feather: 0.1,
        inverted: false,
        follows: false,
    };
    let set_mask = EditCommand::SetMask {
        clip,
        mask: Some(mask),
    };
    let before = apply(&sample(), &[set_mask], &assets()).unwrap();
    let shown_at = |timeline: &Timeline, source: TimeCode| {
        let found = &timeline.tracks()[0].clips[0];
        let Content::Asset {
            source_start,
            speed,
            ..
        } = found.content
        else {
            panic!("the clip plays media");
        };
        let elapsed = speed.source_to_timeline(source - source_start);
        found.mask.as_ref().unwrap().x.sample(elapsed)
    };
    let start = before.tracks()[0].clips[0].source_range().unwrap().start();
    let faster = EditCommand::SetSpeed {
        clip,
        speed: Speed::new(2, 1).unwrap(),
        ripple: false,
    };
    let slipped = EditCommand::Slip {
        clip,
        delta: seconds(1),
    };
    for commands in [
        vec![faster.clone()],
        vec![slipped.clone()],
        vec![faster, slipped],
    ] {
        let after = apply(&before, &commands, &assets()).unwrap();
        for millis in [1500, 2000, 2500] {
            let source = start + TimeCode::from_millis(millis);
            let (expected, shown) = (shown_at(&before, source), shown_at(&after, source));
            assert!((expected - shown).abs() < 1e-4, "{shown} {commands:?}");
        }
    }
}

#[test]
fn effects_keep_their_values_when_the_clip_is_cut_and_are_never_repeated() {
    let clip = clip_id(0);
    let keyframe = |at, value| Keyframe {
        at: seconds(at),
        value,
        easing: Easing::Linear,
    };
    let mut blur = Effect::new(EffectKind::GaussianBlur);
    let moving = Animated::Keyframes(vec![keyframe(0, 0.0), keyframe(4, 80.0)]);
    blur.values.insert(EffectParameter::Amount, moving);
    let add = EditCommand::SetEffects {
        clip,
        effects: vec![blur.clone()],
    };
    let blend = EditCommand::SetBlend {
        clip,
        blend: BlendMode::Screen,
    };
    let before = apply(&sample(), &[add, blend], &assets()).unwrap();
    let split = EditCommand::Split {
        clip,
        at: seconds(1),
    };
    let after = apply(&before, &[split], &assets()).unwrap();
    let shown = |timeline: &Timeline, at: TimeCode| {
        let clip = timeline.tracks()[0].clip_at(at).unwrap();
        assert_eq!(clip.blend, BlendMode::Screen);
        clip.effects[0].sample(EffectParameter::Amount, at - clip.start)
    };
    for millis in [500, 1500, 2500] {
        let at = TimeCode::from_millis(millis);
        assert!((shown(&before, at) - shown(&after, at)).abs() < 1e-3);
    }
    let repeated = EditCommand::SetEffects {
        clip,
        effects: vec![blur.clone(), blur],
    };
    assert!(apply(&sample(), &[repeated], &assets()).is_err());
}

#[test]
fn a_clip_saved_before_the_effects_existed_still_loads() {
    let mut saved = serde_json::to_value(sample()).unwrap();
    let clip = &mut saved["tracks"][0]["clips"][0];
    assert!(clip.get("effects").is_none());
    clip.as_object_mut().unwrap().remove("blend");
    clip["transition_in"] = serde_json::json!({"kind": "slide_left", "duration": 1000});
    let read: Timeline = serde_json::from_value(saved).unwrap();
    let clip = &read.tracks()[0].clips[0];
    assert!(clip.effects.is_empty() && clip.blend == BlendMode::Normal);
    assert_eq!(clip.transition_in.unwrap().easing, Easing::Linear);
}
