use crate::animated::Animated;
use crate::edit::{EditCommand, EditError, Outcome};
use crate::pace::Pace;
use crate::timeline::{Clip, Content, Marker, Timeline, Word};

const LONGEST_TITLE: usize = 8_000;
const LONGEST_CAPTION: usize = 8_000;
const LONGEST_NAME: usize = 200;
const LONGEST_NOTE: usize = 2_000;
const MOST_SPEED_POINTS: usize = 200;

fn letters(text: &str) -> usize {
    text.chars().count()
}

fn spoken(words: &[Word]) -> usize {
    words.iter().map(|word| letters(&word.text) + 1).sum()
}

fn points(pace: &Pace) -> usize {
    match &pace.ramp {
        Some(Animated::Keyframes(points)) => points.len(),
        _ => 0,
    }
}

fn clip_name(clip: &Clip) -> usize {
    clip.name.as_deref().map_or(0, letters)
}

fn longest(sizes: impl Iterator<Item = usize>) -> usize {
    sizes.max().unwrap_or_default()
}

impl Timeline {
    fn every_clip(&self) -> impl Iterator<Item = &Clip> {
        self.scopes().flatten().flat_map(|track| &track.clips)
    }

    fn every_marker(&self) -> impl Iterator<Item = &Marker> {
        let nested = self.nested.iter().flat_map(|sequence| &sequence.markers);
        self.markers.iter().chain(nested)
    }

    fn has_room(
        &self,
        size: usize,
        limit: usize,
        saved: impl Fn(&Self) -> usize,
        too_long: fn(usize) -> EditError,
    ) -> Outcome {
        if size <= limit || size <= saved(self) {
            return Ok(());
        }
        Err(too_long(limit))
    }

    fn accepts_name(&self, size: usize) -> Outcome {
        let saved = |own: &Self| {
            let clips = own.every_clip().map(clip_name);
            longest(clips.chain(own.every_marker().map(|marker| letters(&marker.label))))
        };
        self.has_room(size, LONGEST_NAME, saved, EditError::LongName)
    }

    fn accepts_title(&self, text: &str) -> Outcome {
        let written = |clip: &Clip| match &clip.content {
            Content::Title { title } => letters(&title.text),
            _ => 0,
        };
        let saved = |own: &Self| longest(own.every_clip().map(written));
        self.has_room(letters(text), LONGEST_TITLE, saved, EditError::LongTitle)
    }

    fn accepts_caption(&self, words: &[Word]) -> Outcome {
        let said = |clip: &Clip| match &clip.content {
            Content::Caption { words, .. } => spoken(words),
            _ => 0,
        };
        let saved = |own: &Self| longest(own.every_clip().map(said));
        self.has_room(
            spoken(words),
            LONGEST_CAPTION,
            saved,
            EditError::LongCaption,
        )
    }

    fn accepts_marker(&self, marker: &Marker) -> Outcome {
        self.accepts_name(letters(&marker.label))?;
        let noted = |marker: &Marker| letters(&marker.note);
        let saved = |own: &Self| longest(own.every_marker().map(noted));
        self.has_room(noted(marker), LONGEST_NOTE, saved, EditError::LongNote)
    }

    fn accepts_pace(&self, pace: &Pace) -> Outcome {
        let saved = |own: &Self| longest(own.every_clip().map(|clip| points(&clip.pace)));
        self.has_room(points(pace), MOST_SPEED_POINTS, saved, EditError::LongRamp)
    }

    fn accepts_clip(&self, clip: &Clip) -> Outcome {
        self.accepts_name(clip_name(clip))?;
        self.accepts_pace(&clip.pace)?;
        match &clip.content {
            Content::Title { title } => self.accepts_title(&title.text),
            Content::Caption { words, .. } => self.accepts_caption(words),
            _ => Ok(()),
        }
    }

    pub(crate) fn accepts(&self, command: &EditCommand) -> Outcome {
        match command {
            EditCommand::AddTrack { name, .. } => self.accepts_name(letters(name)),
            EditCommand::AddClips { clips, .. } => clips
                .iter()
                .try_for_each(|(_, clip)| self.accepts_clip(clip)),
            EditCommand::SetTitle { title, .. } => self.accepts_title(&title.text),
            EditCommand::SetCaptionWords { words, .. } => self.accepts_caption(words),
            EditCommand::SetClipName { name, .. } => {
                self.accepts_name(name.as_deref().map_or(0, letters))
            }
            EditCommand::AddMarker { marker } | EditCommand::SetMarker { marker } => {
                self.accepts_marker(marker)
            }
            EditCommand::SetPace { pace, .. } => self.accepts_pace(pace),
            EditCommand::InNested { commands, .. } => {
                commands.iter().try_for_each(|own| self.accepts(own))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated::{Easing, Keyframe};
    use crate::edit::tests::{VIDEO, assets, clip_id, sample, seconds};
    use crate::edit::{Placement, apply};
    use crate::ids::{MarkerId, SequenceId, StyleId, TrackId};
    use crate::time::{Speed, TimeCode};
    use crate::timeline::{Title, TrackKind};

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

    fn caption(letters: usize) -> Vec<Word> {
        vec![Word {
            text: "a".repeat(letters - 1),
            start: TimeCode::ZERO,
            end: seconds(1),
        }]
    }

    fn track(letters: usize) -> EditCommand {
        EditCommand::AddTrack {
            id: TrackId::generate(),
            kind: TrackKind::Video,
            name: "a".repeat(letters),
            index: 0,
        }
    }

    #[test]
    fn captions_and_track_names_have_a_limit() {
        let timeline = sample();
        assert_eq!(timeline.accepts_caption(&caption(LONGEST_CAPTION)), Ok(()));
        assert_eq!(
            timeline.accepts_caption(&caption(8_001)),
            Err(EditError::LongCaption(8_000))
        );
        assert_eq!(refused(track(LONGEST_NAME)), None);
        assert_eq!(refused(track(201)), Some(EditError::LongName(200)));
    }

    fn saved_with(own: &EditCommand, change: impl Fn(&mut serde_json::Value)) -> Timeline {
        let timeline = apply(&sample(), std::slice::from_ref(own), &assets()).unwrap();
        let mut saved = serde_json::to_value(timeline).unwrap();
        change(&mut saved);
        serde_json::from_value(saved).unwrap()
    }

    #[test]
    fn a_note_saved_too_long_moves_and_gets_shorter_but_never_longer() {
        let own = marker(1, 1);
        let saved = saved_with(&own, |saved| {
            saved["markers"][0]["note"] = "a".repeat(5_000).into();
        });
        let EditCommand::AddMarker { marker } = own else {
            unreachable!("the command adds a marker");
        };
        let with = |note: usize| EditCommand::SetMarker {
            marker: Marker {
                at: seconds(3),
                note: "a".repeat(note),
                ..marker.clone()
            },
        };
        for (note, changed) in [(5_000, true), (4_000, true), (5_001, false)] {
            assert_eq!(apply(&saved, &[with(note)], &assets()).is_ok(), changed);
        }
    }

    #[test]
    fn a_title_saved_too_long_can_be_copied() {
        let EditCommand::AddClips { clips, .. } = title(1) else {
            unreachable!("the command adds a title");
        };
        let mut long = clips[0].1.clone();
        long.content = Content::Title {
            title: Title {
                text: "ñ".repeat(9_000),
                style: StyleId::new("title"),
            },
        };
        let mut saved = apply(&sample(), &[title(1)], &assets()).unwrap();
        *saved.clip_mut(long.id).unwrap() = long.clone();
        long.id = clip_id(71);
        long.start = seconds(50);
        let copy = EditCommand::AddClips {
            clips: vec![(VIDEO, long)],
            placement: Placement::Strict,
        };
        assert!(apply(&saved, std::slice::from_ref(&copy), &assets()).is_ok());
        let cut = EditCommand::RemoveClips {
            clips: vec![clip_id(70)],
            ripple: false,
        };
        assert!(apply(&saved, &[cut, copy.clone()], &assets()).is_ok());
        assert_eq!(refused(copy), Some(EditError::LongTitle(8_000)));
    }

    #[test]
    fn a_ramp_saved_with_too_many_points_loses_them_one_by_one() {
        let EditCommand::SetPace { pace, .. } = ramp(300) else {
            unreachable!("the command sets a speed");
        };
        let mut saved = sample();
        saved.clip_mut(clip_id(0)).unwrap().pace = pace;
        let accepts = |points: usize| saved.accepts(&ramp(points)).is_ok();
        assert_eq!([299, 300, 301].map(accepts), [true, true, false]);
    }

    #[test]
    fn the_limits_reach_the_clips_inside_others() {
        let inside = EditCommand::InNested {
            sequence: SequenceId::generate(),
            commands: vec![named(201)],
        };
        assert_eq!(refused(inside), Some(EditError::LongName(200)));
    }
}
