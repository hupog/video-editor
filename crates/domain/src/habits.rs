use crate::edit::EditCommand;
use crate::ids::{ClipId, ProjectId, StyleId};
use crate::publishing::{Rating, Ratings};
use crate::time::TimeCode;
use crate::timeline::{Clip, Content, Timeline, TrackKind, Transition, TransitionKind, Word};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const EXPORTS_TO_LEARN: usize = 5;
const LARGEST_CORRECTION: usize = 2;
const TRANSITION: TimeCode = TimeCode::from_millis(500);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Habit {
    CaptionStyle(StyleId),
    NoCaptions,
    NoTitles,
    Spelling { heard: String, written: String },
    Transition(TransitionKind),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preference {
    pub habit: Habit,
    pub seen: Vec<ProjectId>,
    pub chosen: bool,
}

impl Preference {
    pub fn times(&self, ratings: &Ratings) -> usize {
        let weight = |project| match ratings.get(project) {
            Some(Rating::Liked) => 2,
            Some(Rating::Disliked) => 0,
            None => 1,
        };
        self.seen.iter().map(weight).sum()
    }

    pub fn is_active(&self, ratings: &Ratings) -> bool {
        self.chosen || self.times(ratings) >= EXPORTS_TO_LEARN
    }
}

impl Habit {
    fn replaces(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::CaptionStyle(_) | Self::NoCaptions,
                Self::CaptionStyle(_) | Self::NoCaptions,
            )
            | (Self::Transition(_), Self::Transition(_)) => true,
            (Self::Spelling { heard, .. }, Self::Spelling { heard: other, .. }) => heard == other,
            _ => self == other,
        }
    }
}

fn clips(timeline: &Timeline, kind: TrackKind) -> impl Iterator<Item = &Clip> {
    timeline
        .tracks()
        .iter()
        .filter(move |track| track.kind == kind && !track.state.hidden)
        .flat_map(|track| &track.clips)
        .filter(|clip| !clip.disabled)
}

fn main_clips(timeline: &Timeline) -> Vec<&Clip> {
    timeline
        .tracks()
        .iter()
        .find(|track| track.kind == TrackKind::Video)
        .into_iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| matches!(clip.content, Content::Asset { .. }))
        .collect()
}

fn caption_style(timeline: &Timeline) -> Option<&StyleId> {
    clips(timeline, TrackKind::Caption).find_map(|clip| match &clip.content {
        Content::Caption { style, .. } => Some(style),
        _ => None,
    })
}

fn titles(timeline: &Timeline) -> usize {
    clips(timeline, TrackKind::Video)
        .filter(|clip| matches!(clip.content, Content::Title { .. }))
        .count()
}

fn bare(text: &str) -> &str {
    text.trim_matches(|letter: char| !letter.is_alphanumeric())
}

fn spelling(before: &[Word], after: &[Word]) -> Vec<Habit> {
    if before.len() != after.len() {
        return Vec::new();
    }
    let changed: Vec<_> = before
        .iter()
        .zip(after)
        .map(|(old, new)| (bare(&old.text), bare(&new.text)))
        .filter(|(old, new)| old != new && !old.is_empty() && !new.is_empty())
        .collect();
    if changed.len() > LARGEST_CORRECTION || changed.len() == before.len() && before.len() > 1 {
        return Vec::new();
    }
    changed
        .into_iter()
        .map(|(old, new)| Habit::Spelling {
            heard: old.into(),
            written: new.into(),
        })
        .collect()
}

pub fn corrections(draft: &Timeline, exported: &Timeline) -> Vec<Habit> {
    let mut found = Vec::new();
    match (caption_style(draft), caption_style(exported)) {
        (Some(_), None) => found.push(Habit::NoCaptions),
        (Some(old), Some(new)) if old != new => found.push(Habit::CaptionStyle(new.clone())),
        _ => {}
    }
    if titles(draft) > 0 && titles(exported) == 0 {
        found.push(Habit::NoTitles);
    }
    let words = |timeline| -> HashMap<ClipId, &Vec<Word>> {
        clips(timeline, TrackKind::Caption)
            .filter_map(|clip| match &clip.content {
                Content::Caption { words, .. } => Some((clip.id, words)),
                _ => None,
            })
            .collect()
    };
    let before = words(draft);
    for (id, after) in words(exported) {
        for habit in before
            .get(&id)
            .map_or_else(Vec::new, |old| spelling(old, after))
        {
            if !found.contains(&habit) {
                found.push(habit);
            }
        }
    }
    let joined = |timeline| -> Vec<Option<TransitionKind>> {
        main_clips(timeline)
            .into_iter()
            .skip(1)
            .map(|clip| clip.transition_in.map(|transition| transition.kind))
            .collect()
    };
    let (old, new) = (joined(draft), joined(exported));
    if let Some(kind) = new.iter().flatten().next()
        && old.iter().all(Option::is_none)
        && new.iter().filter(|other| **other == Some(*kind)).count() * 2 > new.len()
    {
        found.push(Habit::Transition(*kind));
    }
    found
}

pub fn learn(preferences: &mut Vec<Preference>, project: ProjectId, habits: Vec<Habit>) {
    for habit in habits {
        preferences.retain(|known| known.habit == habit || !habit.replaces(&known.habit));
        match preferences.iter_mut().find(|known| known.habit == habit) {
            Some(known) if known.seen.contains(&project) => {}
            Some(known) => known.seen.push(project),
            None => preferences.push(Preference {
                habit,
                seen: vec![project],
                chosen: false,
            }),
        }
    }
}

pub fn habitual_edits(
    habits: &[Habit],
    before: &Timeline,
    draft: &Timeline,
    captions_requested: bool,
) -> Vec<EditCommand> {
    let old: HashSet<_> = before.clips().map(|(_, clip)| clip.id).collect();
    let is_new = |clip: &&Clip| !old.contains(&clip.id);
    let captions: Vec<_> = clips(draft, TrackKind::Caption).filter(is_new).collect();
    let mut commands = Vec::new();
    for habit in habits {
        match habit {
            Habit::CaptionStyle(style) => {
                let tracks = draft.tracks().iter();
                commands.extend(
                    tracks
                        .filter(|track| track.kind == TrackKind::Caption && !track.state.locked)
                        .map(|track| EditCommand::SetCaptionStyle {
                            track: track.id,
                            style: style.clone(),
                        }),
                );
            }
            Habit::Transition(kind) => {
                let main = main_clips(draft);
                commands.extend(
                    main.into_iter()
                        .skip(1)
                        .filter(is_new)
                        .filter(|clip| clip.transition_in.is_none() && clip.duration > TRANSITION)
                        .map(|clip| EditCommand::SetTransition {
                            clip: clip.id,
                            transition: Some(Transition {
                                kind: *kind,
                                duration: TRANSITION,
                            }),
                        }),
                );
            }
            Habit::NoCaptions | Habit::NoTitles | Habit::Spelling { .. } => {}
        }
    }
    let written: HashMap<_, _> = habits
        .iter()
        .filter_map(|habit| match habit {
            Habit::Spelling { heard, written } => Some((heard.as_str(), written.as_str())),
            _ => None,
        })
        .collect();
    for clip in &captions {
        let Content::Caption { words, .. } = &clip.content else {
            continue;
        };
        let corrected: Vec<_> = words
            .iter()
            .map(|word| {
                let heard = bare(&word.text);
                Word {
                    text: written.get(heard).map_or_else(
                        || word.text.clone(),
                        |written| word.text.replacen(heard, written, 1),
                    ),
                    ..word.clone()
                }
            })
            .collect();
        if corrected != *words {
            commands.push(EditCommand::SetCaptionWords {
                clip: clip.id,
                words: corrected,
            });
        }
    }
    if habits.contains(&Habit::NoCaptions) && !captions_requested && !captions.is_empty() {
        commands.push(EditCommand::RemoveClips {
            clips: captions.iter().map(|clip| clip.id).collect(),
            ripple: false,
        });
    }
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(name: &str) -> Habit {
        Habit::CaptionStyle(StyleId::new(name))
    }

    #[test]
    fn a_habit_is_active_after_five_different_projects() {
        let mut known = Vec::new();
        let same = ProjectId::generate();
        learn(&mut known, same, vec![style("karaoke")]);
        learn(&mut known, same, vec![style("karaoke")]);
        assert_eq!(known[0].seen.len(), 1);
        for _ in 0..3 {
            learn(&mut known, ProjectId::generate(), vec![style("karaoke")]);
        }
        assert!(!known[0].is_active(&Ratings::new()));
        learn(&mut known, ProjectId::generate(), vec![style("karaoke")]);
        assert!(known[0].is_active(&Ratings::new()));
        learn(&mut known, ProjectId::generate(), vec![style("block")]);
        assert_eq!(known.len(), 1);
        assert_eq!(
            (&known[0].habit, known[0].is_active(&Ratings::new())),
            (&style("block"), false)
        );
    }

    #[test]
    fn liked_exports_teach_twice_and_disliked_ones_teach_nothing() {
        let mut known = Vec::new();
        let projects = [(); 4].map(|()| ProjectId::generate());
        for project in projects {
            learn(&mut known, project, vec![style("karaoke")]);
        }
        let mut ratings = Ratings::from([(projects[0], Rating::Liked)]);
        assert_eq!(known[0].times(&ratings), 5);
        assert!(known[0].is_active(&ratings));
        ratings.insert(projects[1], Rating::Disliked);
        assert_eq!(known[0].times(&ratings), 4);
        assert!(!known[0].is_active(&ratings));
        known[0].chosen = true;
        assert!(known[0].is_active(&ratings));
    }

    #[test]
    fn single_words_are_corrections_and_translations_are_not() {
        let words = |text: &str| -> Vec<Word> {
            text.split(' ')
                .map(|text| Word {
                    text: text.into(),
                    start: TimeCode::ZERO,
                    end: TimeCode::ZERO,
                })
                .collect()
        };
        assert_eq!(
            spelling(
                &words("hola Lauraa, bienvenidos"),
                &words("hola Laura, bienvenidos")
            ),
            [Habit::Spelling {
                heard: "Lauraa".into(),
                written: "Laura".into()
            }]
        );
        assert_eq!(
            spelling(&words("hola a todos"), &words("hello to everyone")),
            []
        );
        assert_eq!(spelling(&words("hola todos"), &words("hola")), []);
    }
}
