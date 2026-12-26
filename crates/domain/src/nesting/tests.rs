use super::*;
use crate::edit::{Edge, Placement, TrimMode, apply};
use crate::history::{History, Revision};
use crate::ids::AssetId;
use crate::timeline::{AssetCatalog, AssetFacts, Canvas, ColorAdjust, TransitionKind};
use uuid::Uuid;

const ASSET: AssetId = AssetId::from_uuid(Uuid::from_u128(1));
const VIDEO: TrackId = TrackId::from_uuid(Uuid::from_u128(10));
const UPPER: TrackId = TrackId::from_uuid(Uuid::from_u128(11));
const VOICE: TrackId = TrackId::from_uuid(Uuid::from_u128(12));
const MUSIC: TrackId = TrackId::from_uuid(Uuid::from_u128(13));
const INNER: SequenceId = SequenceId::from_uuid(Uuid::from_u128(20));

fn seconds(value: i64) -> TimeCode {
    TimeCode::from_millis(value * 1000)
}

fn id(value: u128) -> ClipId {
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

fn footage(value: u128, start: i64, length: i64) -> Clip {
    let content = Content::Asset {
        asset_id: ASSET,
        source_start: seconds(start),
        speed: Speed::NORMAL,
    };
    let mut clip = Clip::new(id(value), seconds(start), seconds(length), content);
    clip.link = Some(LinkId::from_uuid(Uuid::from_u128(50 + value % 10)));
    clip
}

fn sample() -> Timeline {
    let base = Timeline::new(SequenceId::from_uuid(Uuid::from_u128(9)), Canvas::VERTICAL).unwrap();
    let track = |id, kind| EditCommand::AddTrack {
        id,
        kind,
        name: "own".into(),
        index: usize::MAX,
    };
    let mut layer = Clip::new(id(20), seconds(12), seconds(4), Content::Adjustment);
    layer.color.exposure = 1.0;
    let mut music = footage(30, 0, 40);
    music.link = None;
    music.sound.duck_db = 12.0;
    let mut clips = vec![(UPPER, layer), (MUSIC, music)];
    for index in 0..4_u8 {
        let (own, at) = (u128::from(index), i64::from(index) * 10);
        clips.push((VIDEO, footage(own, at, 10)));
        clips.push((VOICE, footage(own + 10, at, 10)));
    }
    let commands = [
        track(VIDEO, TrackKind::Video),
        track(UPPER, TrackKind::Video),
        track(VOICE, TrackKind::Audio),
        track(MUSIC, TrackKind::Audio),
        EditCommand::AddClips {
            clips,
            placement: Placement::Strict,
        },
    ];
    apply(&base, &commands, &assets()).unwrap()
}

fn edited(timeline: &Timeline, command: EditCommand) -> Result<Timeline, EditError> {
    apply(timeline, &[command], &assets())
}

fn nest(clips: &[u128], sequence: SequenceId) -> EditCommand {
    EditCommand::Nest {
        clips: clips.iter().copied().map(id).collect(),
        sequence,
    }
}

fn picture(sequence: SequenceId) -> ClipId {
    ClipId::from_uuid(sequence.part("picture"))
}

fn middle() -> Timeline {
    edited(&sample(), nest(&[1, 2, 20], INNER)).unwrap()
}

fn layout(timeline: &Timeline, track: TrackId) -> Vec<(i64, i64)> {
    let clips = &timeline.track(track).unwrap().clips;
    clips
        .iter()
        .map(|clip| (clip.start.as_millis() / 1000, clip.end().as_millis() / 1000))
        .collect()
}

#[test]
fn chosen_clips_and_their_sound_become_one_linked_clip() {
    let timeline = middle();
    for track in [VIDEO, VOICE] {
        assert_eq!(layout(&timeline, track), [(0, 10), (10, 30), (30, 40)]);
    }
    assert_eq!(layout(&timeline, UPPER), []);
    let shown = &timeline.track(VIDEO).unwrap().clips[1];
    let heard = &timeline.track(VOICE).unwrap().clips[1];
    assert!(shown.link.is_some());
    assert_eq!(shown.link, heard.link);
    let inner = timeline.opened(INNER).unwrap();
    assert_eq!(layout(&inner, VIDEO), [(0, 10), (10, 20)]);
    assert_eq!(layout(&inner, VOICE), [(0, 10), (10, 20)]);
    assert_eq!(layout(&inner, UPPER), [(2, 6)]);
}

#[test]
fn nesting_and_undoing_it_by_hand_gives_the_original_edit_back() {
    let restored = edited(
        &middle(),
        EditCommand::Unnest {
            clip: picture(INNER),
        },
    );
    assert_eq!(restored.unwrap(), sample());
}

#[test]
fn nesting_editing_inside_and_unnesting_are_undone_in_one_step_each() {
    let mut history = History::new(sample(), Revision(0));
    let inside = vec![EditCommand::SetColor {
        clip: id(1),
        color: ColorAdjust {
            exposure: 0.5,
            ..ColorAdjust::default()
        },
    }];
    let commands = [
        nest(&[1, 2, 20], INNER),
        EditCommand::InNested {
            sequence: INNER,
            commands: inside,
        },
        EditCommand::Unnest {
            clip: picture(INNER),
        },
    ];
    let mut states = vec![history.timeline().clone()];
    let mut stored = Vec::new();
    for command in commands {
        let deltas = history.apply(&[command], &assets()).unwrap().unwrap();
        let saved = serde_json::to_string(&deltas).unwrap();
        stored.push(serde_json::from_str(&saved).unwrap());
        states.push(history.timeline().clone());
    }
    let last = Timeline::clone(history.timeline());
    let mut restored = History::restore(last, Revision(3), stored, 3);
    for expected in states.iter().rev().skip(1) {
        assert!(restored.undo());
        assert_eq!(restored.timeline(), expected);
    }
    for expected in &states[1..] {
        assert!(restored.redo());
        assert_eq!(restored.timeline(), expected);
    }
}

#[test]
fn both_halves_of_a_split_show_an_edit_made_inside() {
    let halves = edited(
        &middle(),
        EditCommand::Split {
            clip: picture(INNER),
            at: seconds(17),
        },
    )
    .unwrap();
    let inside = EditCommand::InNested {
        sequence: INNER,
        commands: vec![EditCommand::RemoveClips {
            clips: vec![id(20)],
            ripple: false,
        }],
    };
    let changed = edited(&halves, inside).unwrap();
    assert_eq!(changed.sequences().len(), 1);
    assert_eq!(layout(&changed, VIDEO).len(), 4);
    let flat = changed.unnested();
    assert_eq!(
        layout(&flat, VIDEO),
        [(0, 10), (10, 17), (17, 20), (20, 30), (30, 40)]
    );
    assert_eq!(flat.sequences(), []);
    assert_eq!(layout(&flat, UPPER), []);
    assert!(flat.validate(&assets()).is_ok());
}

#[test]
fn unnesting_after_a_trim_only_brings_back_what_was_seen() {
    let trimmed = edited(
        &middle(),
        EditCommand::Trim {
            clip: picture(INNER),
            edge: Edge::Start,
            delta: seconds(5),
            mode: TrimMode::Normal,
        },
    )
    .unwrap();
    let flat = trimmed.unnested();
    assert_eq!(
        layout(&flat, VIDEO),
        [(0, 10), (15, 20), (20, 30), (30, 40)]
    );
    assert_eq!(layout(&flat, UPPER), [(15, 16)]);
    let first = &flat.track(VIDEO).unwrap().clips[1];
    assert_eq!(first.source_range().unwrap().start(), seconds(15));
    assert_eq!(first.link, flat.track(VOICE).unwrap().clips[1].link);
}

#[test]
fn a_nested_clip_cannot_be_stretched_past_what_it_holds() {
    let longer = |timeline: &Timeline| {
        edited(
            timeline,
            EditCommand::Trim {
                clip: picture(INNER),
                edge: Edge::End,
                delta: seconds(1),
                mode: TrimMode::Ripple,
            },
        )
    };
    let timeline = middle();
    assert!(matches!(
        longer(&timeline),
        Err(EditError::Violation(Violation::OutsideSource(_)))
    ));
    let added = EditCommand::InNested {
        sequence: INNER,
        commands: vec![EditCommand::AddClips {
            clips: vec![(VIDEO, footage(5, 20, 5))],
            placement: Placement::Strict,
        }],
    };
    assert!(longer(&edited(&timeline, added).unwrap()).is_ok());
}

#[test]
fn an_edit_inside_may_leave_the_outer_clip_longer_than_its_content() {
    let shorter = EditCommand::InNested {
        sequence: INNER,
        commands: vec![EditCommand::RemoveClips {
            clips: vec![id(2)],
            ripple: false,
        }],
    };
    let timeline = edited(&middle(), shorter).unwrap();
    assert_eq!(layout(&timeline, VIDEO)[1], (10, 30));
    let moved = EditCommand::Split {
        clip: picture(INNER),
        at: seconds(15),
    };
    assert!(edited(&timeline, moved).is_ok());
}

#[test]
fn a_transition_from_an_outer_clip_moves_to_the_nested_one_and_back() {
    let transition = Transition::new(TransitionKind::Dissolve, seconds(1));
    let before = edited(
        &sample(),
        EditCommand::SetTransition {
            clip: id(1),
            transition: Some(transition),
        },
    )
    .unwrap();
    let timeline = edited(&before, nest(&[1, 2], INNER)).unwrap();
    let (_, clip) = timeline.clip(picture(INNER)).unwrap();
    assert_eq!(clip.transition_in, Some(transition));
    assert_eq!(timeline.unnested(), before);
}

#[test]
fn muted_and_louder_tracks_sound_the_same_inside() {
    let state = |id, state| EditCommand::SetTrackState { id, state };
    let commands = [
        state(
            VOICE,
            TrackState {
                gain_db: -6.0,
                ..TrackState::default()
            },
        ),
        state(
            MUSIC,
            TrackState {
                muted: true,
                gain_db: 3.0,
                ..TrackState::default()
            },
        ),
    ];
    let before = apply(&sample(), &commands, &assets()).unwrap();
    let timeline = edited(&before, nest(&[0, 1, 2, 3, 30], INNER)).unwrap();
    let inner = timeline.opened(INNER).unwrap();
    assert_eq!(inner.track(VOICE).unwrap().state, TrackState::default());
    assert!(inner.track(MUSIC).unwrap().state.muted);
    assert_eq!(timeline.unnested(), before);
}

#[test]
fn the_effects_of_a_track_sound_once_and_come_back_when_unnesting() {
    let effects = |pan| SoundEffects {
        pan,
        ..SoundEffects::default()
    };
    let with = |id, pan| EditCommand::SetTrackState {
        id,
        state: TrackState {
            effects: effects(pan),
            ..TrackState::default()
        },
    };
    let commands = [with(VOICE, -0.5), with(MUSIC, 0.5)];
    let before = apply(&sample(), &commands, &assets()).unwrap();
    let alone = edited(&before, nest(&[0, 1], INNER)).unwrap();
    let inner = alone.opened(INNER).unwrap();
    assert!(inner.track(VOICE).unwrap().state.effects.is_neutral());
    assert_eq!(alone.unnested(), before);
    let both = edited(&before, nest(&[0, 1, 2, 3, 30], INNER)).unwrap();
    let inner = both.opened(INNER).unwrap();
    assert_eq!(inner.track(MUSIC).unwrap().state.effects, effects(0.5));
    let outer = both.clip(ClipId::from_uuid(INNER.part("sound"))).unwrap().0;
    assert!(outer.state.effects.is_neutral());
    let flat = both.unnested();
    for (id, pan) in [(VOICE, -0.5), (MUSIC, 0.5)] {
        let clips = layout(&before, id);
        let track = flat
            .tracks()
            .iter()
            .find(|track| track.state.effects == effects(pan) && layout(&flat, track.id) == clips);
        assert!(track.is_some(), "{pan}");
    }
}

#[test]
fn a_crowded_track_sends_the_nested_clip_to_a_new_one() {
    let timeline = edited(&sample(), nest(&[0, 2], INNER)).unwrap();
    let (track, clip) = timeline.clip(picture(INNER)).unwrap();
    assert_eq!((clip.start, clip.end()), (seconds(0), seconds(30)));
    assert_ne!(track.id, VIDEO);
    assert_eq!(timeline.tracks()[1].id, track.id);
    let flat = timeline.unnested();
    assert_eq!(layout(&flat, VIDEO), layout(&sample(), VIDEO));
    assert_eq!(layout(&flat, VOICE), layout(&sample(), VOICE));
}

#[test]
fn locked_and_missing_clips_are_not_nested() {
    let locked = EditCommand::SetTrackState {
        id: VOICE,
        state: TrackState {
            locked: true,
            ..TrackState::default()
        },
    };
    let timeline = edited(&sample(), locked).unwrap();
    assert_eq!(
        edited(&timeline, nest(&[1], INNER)),
        Err(EditError::Locked(VOICE))
    );
    assert_eq!(
        edited(&sample(), nest(&[], INNER)),
        Err(EditError::NotApplicable)
    );
}

#[test]
fn nesting_has_a_limited_depth() {
    let mut timeline = sample();
    let level = |value: u128| SequenceId::from_uuid(Uuid::from_u128(30 + value));
    for value in 0..4 {
        let clips = if value == 0 {
            vec![id(0)]
        } else {
            vec![picture(level(value - 1))]
        };
        let sequence = level(value);
        timeline = edited(&timeline, EditCommand::Nest { clips, sequence }).unwrap();
    }
    let deeper = EditCommand::Nest {
        clips: vec![picture(level(3))],
        sequence: level(4),
    };
    assert_eq!(
        edited(&timeline, deeper),
        Err(Violation::NestedTooDeep.into())
    );
    assert_eq!(timeline.unnested(), sample());
}

#[test]
fn a_sequence_cannot_contain_itself() {
    let timeline = middle();
    let mut copy = timeline.clip(picture(INNER)).unwrap().1.clone();
    copy.id = id(40);
    copy.link = None;
    copy.start = seconds(20);
    let inside = EditCommand::InNested {
        sequence: INNER,
        commands: vec![EditCommand::AddClips {
            clips: vec![(VIDEO, copy)],
            placement: Placement::Strict,
        }],
    };
    assert_eq!(
        edited(&timeline, inside),
        Err(Violation::NestedTooDeep.into())
    );
}

fn crafted(change: impl FnOnce(&mut serde_json::Value)) -> serde_json::Result<Timeline> {
    let mut saved = serde_json::to_value(middle()).unwrap();
    change(&mut saved);
    serde_json::from_value(saved)
}

#[test]
fn a_crafted_file_with_a_cycle_a_missing_sequence_or_an_explosion_is_rejected() {
    assert!(crafted(|_| ()).is_ok());
    let nested = |saved: &serde_json::Value| saved["tracks"][0]["clips"][1].clone();
    let cycle = crafted(|saved| {
        let clip = nested(saved);
        saved["nested"][0]["tracks"][0]["clips"] = serde_json::json!([clip]);
    });
    assert!(cycle.unwrap_err().to_string().contains("contains itself"));
    let missing = crafted(|saved| saved["nested"] = serde_json::json!([]));
    assert!(missing.unwrap_err().to_string().contains("does not exist"));
    let explosion = crafted(|saved| {
        let level = |value: u128| Uuid::from_u128(500 + value).to_string();
        let mut sequences = Vec::new();
        for value in 0..4 {
            let clips: Vec<_> = (0..12_i64)
                .map(|index| {
                    let mut clip = nested(saved);
                    clip["id"] = Uuid::from_u128(900 + u128::try_from(index).unwrap())
                        .to_string()
                        .into();
                    clip["start"] = (index * seconds(20).ticks()).into();
                    clip["content"] = if value == 0 {
                        serde_json::json!({"type": "adjustment"})
                    } else {
                        let mut content = clip["content"].clone();
                        content["sequence"] = level(value - 1).into();
                        content
                    };
                    clip
                })
                .collect();
            let mut track = saved["tracks"][0].clone();
            track["clips"] = clips.into();
            sequences.push(serde_json::json!({"id": level(value), "tracks": [track]}));
        }
        saved["nested"].as_array_mut().unwrap().extend(sequences);
    });
    assert!(explosion.unwrap_err().to_string().contains("too many"));
}

#[test]
fn a_project_saved_before_nesting_still_loads() {
    let saved = serde_json::to_value(sample()).unwrap();
    assert!(saved.get("nested").is_none());
    assert_eq!(serde_json::from_value::<Timeline>(saved).unwrap(), sample());
    let old = r#"{"header":null,"upserts":[],"removals":[]}"#;
    assert!(
        serde_json::from_str::<crate::Delta>(old)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_edit_inside_cannot_pass_the_longest_edit() {
    let placed = |hours: i64| {
        let mut far = Clip::new(
            id(60),
            seconds(hours * 3600),
            seconds(1),
            Content::Adjustment,
        );
        far.link = None;
        let inside = EditCommand::InNested {
            sequence: INNER,
            commands: vec![EditCommand::AddClips {
                clips: vec![(UPPER, far)],
                placement: Placement::Strict,
            }],
        };
        edited(&middle(), inside)
    };
    assert!(placed(23).is_ok());
    assert_eq!(placed(24), Err(Violation::TooLong(id(60)).into()));
}

#[test]
fn a_nested_clip_of_another_pace_does_not_keep_the_others_nested() {
    const OTHER: SequenceId = SequenceId::from_uuid(uuid::Uuid::from_u128(77));
    let first = edited(&sample(), nest(&[0], INNER)).unwrap();
    let both = edited(&first, nest(&[2], OTHER)).unwrap();
    let paced = edited(
        &both,
        EditCommand::SetPace {
            clip: picture(INNER),
            speed: Speed::NORMAL,
            pace: crate::pace::Pace {
                direction: crate::pace::Direction::Backward,
                ..crate::pace::Pace::default()
            },
            ripple: true,
        },
    )
    .unwrap();
    let flat = paced.unnested();
    assert!(flat.clip(picture(INNER)).is_some());
    assert!(flat.clip(picture(OTHER)).is_none());
}
