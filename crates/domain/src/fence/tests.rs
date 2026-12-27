use super::*;
use crate::edit::tests::{VIDEO, any_command, assets, clip_id, footage, sample, seconds};
use crate::edit::{Edge, EditCommand, Placement, TrimMode, apply};
use crate::ids::MarkerId;
use crate::timeline::{Marker, TextStyle};
use proptest::prelude::*;

fn middle() -> Fence {
    Fence::around(&sample(), None, &[clip_id(1)]).unwrap()
}

fn after(commands: &[EditCommand]) -> Timeline {
    apply(&sample(), commands, &assets()).unwrap()
}

fn trim(clip: u128, delta: i64) -> EditCommand {
    EditCommand::Trim {
        clip: clip_id(clip),
        edge: Edge::End,
        delta: seconds(delta),
        mode: TrimMode::Ripple,
    }
}

fn remove(clip: u128) -> EditCommand {
    EditCommand::RemoveClips {
        clips: vec![clip_id(clip)],
        ripple: true,
    }
}

#[test]
fn the_chosen_clip_can_change_and_the_rest_only_follows() {
    let fence = middle();
    assert_eq!(fence.check(&sample()), Ok(()));
    assert_eq!(fence.check(&after(&[trim(1, -4)])), Ok(()));
    assert_eq!(fence.check(&after(&[remove(1)])), Ok(()));
    assert_eq!(fence.check(&after(&[trim(2, -4)])), Err(Trespass::Clip));
    assert_eq!(fence.check(&after(&[remove(0)])), Err(Trespass::Clip));
}

#[test]
fn nothing_new_appears_outside_the_chosen_part() {
    let add = |at| EditCommand::AddClips {
        clips: vec![(VIDEO, footage(60, at, 2, 0))],
        placement: Placement::Strict,
    };
    let (gap, end) = (after(&[remove(1), add(20)]), after(&[add(40)]));
    assert_eq!(middle().check(&end), Err(Trespass::Place));
    assert_eq!(middle().check(&gap), Err(Trespass::Place));
    assert_eq!(middle().check(&after(&[trim(1, -4), trim(1, 2)])), Ok(()));
}

#[test]
fn the_design_and_the_markers_are_protected() {
    let style = EditCommand::SetTextStyle {
        style: TextStyle {
            size: 2.0,
            ..TextStyle::default()
        },
    };
    assert_eq!(middle().check(&after(&[style])), Err(Trespass::Whole));
    let marker = Marker {
        id: MarkerId::generate(),
        at: seconds(2),
        label: "a".into(),
        note: String::new(),
        tint: None,
    };
    let base = after(&[EditCommand::AddMarker {
        marker: marker.clone(),
    }]);
    let fence = Fence::around(&base, None, &[clip_id(1)]).unwrap();
    assert_eq!(fence.check(&sample()), Err(Trespass::Whole));
}

#[test]
fn a_nested_clip_is_protected_inside_too() {
    let sequence = SequenceId::generate();
    let base = after(&[EditCommand::Nest {
        clips: vec![clip_id(0)],
        sequence,
    }]);
    let inner = EditCommand::InNested {
        sequence,
        commands: vec![EditCommand::SetClipName {
            clip: clip_id(0),
            name: Some("x".into()),
        }],
    };
    let changed = apply(&base, &[inner], &assets()).unwrap();
    let outside = Fence::around(&base, None, &[clip_id(1)]).unwrap();
    assert_eq!(outside.check(&changed), Err(Trespass::Nested));
    let holder = base.track(VIDEO).unwrap().clips[0].id;
    let around = Fence::around(&base, None, &[holder]).unwrap();
    assert_eq!(around.check(&changed), Ok(()));
    let within = Fence::around(&base, Some(sequence), &[clip_id(0)]).unwrap();
    assert_eq!(within.check(&changed), Ok(()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn what_passes_leaves_every_other_clip_as_it_was(commands in prop::collection::vec(any_command(), 1..6)) {
        let base = sample();
        let mut timeline = base.clone();
        for command in commands {
            timeline = apply(&timeline, &[command], &assets()).unwrap_or(timeline);
        }
        if middle().check(&timeline).is_ok() {
            for id in [0, 10, 20, 2, 12, 22].map(clip_id) {
                let (old, new) = (base.clip(id).unwrap().1, timeline.clip(id).unwrap().1);
                let still = Clip { start: old.start, ..new.clone() };
                prop_assert_eq!(&still, old);
            }
            prop_assert_eq!(timeline.clip(clip_id(0)).unwrap().1.start, seconds(0));
        }
    }
}
