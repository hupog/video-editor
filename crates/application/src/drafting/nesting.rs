use super::{Drafting, NestClips};
use crate::mapping;
use contracts::LanguageDto;
use domain::{Clip, Content, EditCommand, SequenceId, TrackId, TrackKind};

impl Drafting {
    pub(super) fn look(&mut self) {
        let opened = self.scope.and_then(|scope| self.project.opened(scope));
        self.timeline = opened.unwrap_or_else(|| self.project.clone());
    }

    pub(super) fn enter(&mut self, scope: Option<SequenceId>) -> Result<(), String> {
        self.scope = scope;
        self.look();
        for track in [
            &mut self.main,
            &mut self.sound,
            &mut self.titles,
            &mut self.captions,
        ] {
            *track = TrackId::generate();
        }
        self.caption_refs.clear();
        self.other_refs.clear();
        self.prepare_tracks()?;
        self.name_captions();
        self.name_others();
        self.clips.clear();
        self.name_new_clips();
        Ok(())
    }

    pub(super) fn name_new_clips(&mut self) {
        let main = self.timeline.track(self.main);
        let clips: Vec<_> = main
            .into_iter()
            .flat_map(|track| &track.clips)
            .map(|clip| clip.id)
            .collect();
        self.clips.retain(|_, id| self.timeline.clip(*id).is_some());
        let mut number = 0;
        for id in clips {
            if self.clips.values().any(|known| *known == id) {
                continue;
            }
            let name = loop {
                number += 1;
                let name = format!("c{number}");
                if !self.clips.contains_key(&name) {
                    break name;
                }
            };
            self.clips.insert(name, id);
        }
    }

    pub(super) fn nest_clips(&mut self, request: NestClips) -> Result<String, String> {
        if self.clips.contains_key(&request.r#ref) {
            return Err(format!("ref {} already exists", request.r#ref));
        }
        let mut clips = Vec::new();
        for name in &request.refs {
            let block = self.block(&self.find(name)?);
            clips.extend(block.into_iter().map(|(_, clip)| clip.id));
        }
        let sequence = SequenceId::generate();
        self.atomically(|draft| {
            draft.edit(vec![EditCommand::Nest { clips, sequence }])?;
            let main = draft.timeline.track(draft.main).ok_or("no main track")?;
            let is_new = |clip: &&Clip| {
                matches!(clip.content, Content::Nested { sequence: own, .. } if own == sequence)
            };
            let clip = main.clips.iter().find(is_new).map(|clip| clip.id);
            let clip = clip.ok_or("choose clips that follow each other in the main track")?;
            draft.clips.insert(request.r#ref, clip);
            draft.name_new_clips();
            Ok(())
        })
    }

    pub(super) fn unnest_clip(&mut self, name: &str) -> Result<String, String> {
        let clip = self.find(name)?.id;
        let lost = mapping::montage_of(&self.timeline).lost_by_unnesting(*clip.as_uuid());
        self.edit(vec![EditCommand::Unnest { clip }])?;
        self.name_new_clips();
        let lost = lost
            .into_iter()
            .map(|group| group.name(LanguageDto::English).to_lowercase());
        let lost = lost.collect::<Vec<_>>().join(", ");
        let warning = if lost.is_empty() {
            lost
        } else {
            format!("; {name} had its own {lost}, now lost: set it again on its clips if needed")
        };
        Ok(format!(
            "{}{warning}\n{}",
            self.status(),
            self.describe_timeline()
        ))
    }

    pub(super) fn open_nested(&mut self, name: &str) -> Result<String, String> {
        let Content::Nested { sequence, .. } = self.find(name)?.content else {
            return Err(format!("clip {name} is not nested"));
        };
        self.outer.push(self.scope);
        self.enter(Some(sequence))?;
        Ok(format!("ok, inside {name}:\n{}", self.describe_timeline()))
    }

    pub(super) fn close_nested(&mut self) -> Result<String, String> {
        let outer = self.outer.pop().ok_or("no nested clip is open")?;
        self.enter(outer)?;
        Ok(format!("ok, outside:\n{}", self.describe_timeline()))
    }

    fn pictures_inside<'a>(&'a self, clip: &'a Clip) -> impl Iterator<Item = &'a Clip> {
        let sequence = match clip.content {
            Content::Nested { sequence, .. } => self.project.sequence(sequence),
            _ => None,
        };
        sequence
            .into_iter()
            .flat_map(domain::Sequence::tracks)
            .filter(|track| track.kind == TrackKind::Video)
            .flat_map(|track| &track.clips)
            .filter(|own| {
                let range = clip.source_range();
                !own.disabled
                    && range
                        .is_some_and(|shown| own.start < shown.end() && shown.start() < own.end())
            })
    }

    pub(super) fn spoken_inside(&self, clip: &Clip) -> String {
        let spoken = self.pictures_inside(clip).map(|own| self.spoken(own));
        let spoken: Vec<_> = spoken.filter(|text| !text.is_empty()).collect();
        spoken.join(" ")
    }

    pub(super) fn describe_nested(&self, clip: &Clip) -> String {
        if !matches!(clip.content, Content::Nested { .. }) {
            return String::new();
        }
        format!(
            "{}: nested clip with {} clips inside, shown at {}-{} ms, says: {}\n",
            self.name_of(clip.id),
            self.pictures_inside(clip).count(),
            clip.start.as_millis(),
            clip.end().as_millis(),
            self.spoken_inside(clip)
        )
    }
}
