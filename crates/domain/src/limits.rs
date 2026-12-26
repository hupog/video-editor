use crate::animated::Animated;
use crate::edit::{EditCommand, EditError, Outcome};
use crate::pace::Pace;
use crate::timeline::{Clip, Content, Marker};

const LONGEST_TITLE: usize = 8_000;
const LONGEST_NAME: usize = 200;
const LONGEST_NOTE: usize = 2_000;
const MOST_SPEED_POINTS: usize = 200;

fn fits(text: &str, longest: usize, too_long: EditError) -> Outcome {
    match text.chars().nth(longest) {
        Some(_) => Err(too_long),
        None => Ok(()),
    }
}

fn is_named(name: &str) -> Outcome {
    fits(name, LONGEST_NAME, EditError::LongName(LONGEST_NAME))
}

fn is_written(text: &str) -> Outcome {
    fits(text, LONGEST_TITLE, EditError::LongTitle(LONGEST_TITLE))
}

fn is_noted(marker: &Marker) -> Outcome {
    is_named(&marker.label)?;
    let too_long = EditError::LongNote(LONGEST_NOTE);
    fits(&marker.note, LONGEST_NOTE, too_long)
}

fn is_paced(pace: &Pace) -> Outcome {
    match &pace.ramp {
        Some(Animated::Keyframes(points)) if points.len() > MOST_SPEED_POINTS => {
            Err(EditError::LongRamp(MOST_SPEED_POINTS))
        }
        _ => Ok(()),
    }
}

fn is_added(clip: &Clip) -> Outcome {
    is_named(clip.name.as_deref().unwrap_or_default())?;
    is_paced(&clip.pace)?;
    match &clip.content {
        Content::Title { title } => is_written(&title.text),
        _ => Ok(()),
    }
}

pub(crate) fn check(command: &EditCommand) -> Outcome {
    match command {
        EditCommand::AddClips { clips, .. } => {
            clips.iter().try_for_each(|(_, clip)| is_added(clip))
        }
        EditCommand::SetTitle { title, .. } => is_written(&title.text),
        EditCommand::SetClipName { name, .. } => is_named(name.as_deref().unwrap_or_default()),
        EditCommand::AddMarker { marker } | EditCommand::SetMarker { marker } => is_noted(marker),
        EditCommand::SetPace { pace, .. } => is_paced(pace),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated::{Easing, Keyframe};
    use crate::edit::tests::{VIDEO, assets, clip_id, sample, seconds};
    use crate::edit::{Placement, apply};
    use crate::ids::{MarkerId, StyleId};
    use crate::time::{Speed, TimeCode};
    use crate::timeline::Title;

    fn refused(command: EditCommand) -> Option<EditError> {
        apply(&sample(), &[command], &assets()).err()
    }

    fn title(letters: usize) -> EditCommand {
        let title = Title {
            text: "ñ".repeat(letters),
            style: StyleId::new("title"),
        };
        let clip = Clip::new(
            clip_id(70),
            seconds(40),
            seconds(2),
            Content::Title { title },
        );
        EditCommand::AddClips {
            clips: vec![(VIDEO, clip)],
            placement: Placement::Strict,
        }
    }

    fn marker(label: usize, note: usize) -> EditCommand {
        EditCommand::AddMarker {
            marker: Marker {
                id: MarkerId::generate(),
                at: seconds(1),
                label: "a".repeat(label),
                note: "a".repeat(note),
                tint: None,
            },
        }
    }

    fn named(letters: usize) -> EditCommand {
        EditCommand::SetClipName {
            clip: clip_id(0),
            name: Some("a".repeat(letters)),
        }
    }

    fn ramp(points: usize) -> EditCommand {
        let point = |index: usize| Keyframe {
            at: TimeCode::from_millis(i64::try_from(index).unwrap()),
            value: 1.0,
            easing: Easing::Linear,
        };
        EditCommand::SetPace {
            clip: clip_id(0),
            speed: Speed::NORMAL,
            pace: Pace {
                ramp: Some(Animated::Keyframes((0..points).map(point).collect())),
                ..Pace::default()
            },
            ripple: false,
        }
    }

    #[test]
    fn texts_and_speeds_up_to_the_limit_are_accepted() {
        for command in [
            title(LONGEST_TITLE),
            marker(LONGEST_NAME, LONGEST_NOTE),
            named(LONGEST_NAME),
            ramp(MOST_SPEED_POINTS),
        ] {
            assert_eq!(refused(command), None);
        }
    }

    #[test]
    fn texts_and_speeds_over_the_limit_are_refused_with_the_limit() {
        for (command, error) in [
            (title(8_001), EditError::LongTitle(8_000)),
            (marker(201, 0), EditError::LongName(200)),
            (marker(0, 2_001), EditError::LongNote(2_000)),
            (named(201), EditError::LongName(200)),
            (ramp(201), EditError::LongRamp(200)),
        ] {
            assert_eq!(refused(command), Some(error));
        }
    }

    #[test]
    fn a_project_saved_with_a_longer_name_still_opens_and_changes() {
        let mut saved = serde_json::to_value(sample()).unwrap();
        saved["tracks"][0]["clips"][0]["name"] = "a".repeat(5_000).into();
        let opened: crate::Timeline = serde_json::from_value(saved).unwrap();
        let split = EditCommand::Split {
            clip: clip_id(0),
            at: seconds(5),
        };
        assert!(apply(&opened, &[split], &assets()).is_ok());
    }
}
