use crate::ids::{ClipId, SequenceId};
use crate::nesting::opened;
use crate::time::TimeCode;
use crate::timeline::{Clip, Content, Timeline, Track};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Trespass {
    #[error("a protected clip would change")]
    Clip,
    #[error("something would be placed outside the chosen part")]
    Place,
    #[error("the design, the tracks or the markers of the whole edit would change")]
    Whole,
    #[error("the inside of a protected nested clip would change")]
    Nested,
}

#[derive(Clone, Debug)]
pub struct Fence {
    base: Timeline,
    scope: Option<SequenceId>,
    inside: HashSet<ClipId>,
    start: TimeCode,
    end: TimeCode,
}

fn shown(timeline: &Timeline, scope: Option<SequenceId>) -> Option<Timeline> {
    scope.map_or_else(
        || Some(timeline.clone()),
        |sequence| timeline.opened(sequence),
    )
}

fn is_over(clip: &Clip, holders: &[(TimeCode, TimeCode)]) -> bool {
    matches!(
        clip.content,
        Content::Caption { .. } | Content::Title { .. } | Content::Shape { .. }
    ) && holders
        .iter()
        .any(|(start, end)| *start <= clip.start && clip.end() <= *end)
}

fn reachable<'a>(
    timeline: &Timeline,
    clips: impl Iterator<Item = &'a Clip>,
) -> HashSet<SequenceId> {
    let mut found = HashSet::new();
    let mut pending: Vec<_> = clips.filter_map(opened).collect();
    while let Some(sequence) = pending.pop() {
        if found.insert(sequence)
            && let Some(own) = timeline.sequence(sequence)
        {
            let clips = own.tracks().iter().flat_map(|track| &track.clips);
            pending.extend(clips.filter_map(opened));
        }
    }
    found
}

fn has_same_header(before: &Track, after: Option<&Track>) -> bool {
    after.is_some_and(|after| {
        before.kind == after.kind && before.name == after.name && before.state == after.state
    })
}

impl Fence {
    pub fn around(base: &Timeline, scope: Option<SequenceId>, clips: &[ClipId]) -> Option<Self> {
        let timeline = shown(base, scope)?;
        let chosen: HashSet<_> = timeline.linked(clips).ok()?.into_iter().collect();
        let holders: Vec<_> = timeline
            .clips()
            .filter(|(_, clip)| chosen.contains(&clip.id))
            .map(|(_, clip)| (clip.start, clip.end()))
            .collect();
        let inside = timeline
            .clips()
            .filter(|(track, clip)| {
                !track.state.locked && (chosen.contains(&clip.id) || is_over(clip, &holders))
            })
            .map(|(_, clip)| clip.id)
            .collect();
        Some(Self {
            base: base.clone(),
            scope,
            inside,
            start: holders.iter().map(|(start, _)| *start).min()?,
            end: holders.iter().map(|(_, end)| *end).max()?,
        })
    }

    pub fn between(
        base: &Timeline,
        scope: Option<SequenceId>,
        start: TimeCode,
        end: TimeCode,
    ) -> Option<Self> {
        let inside = shown(base, scope)?
            .clips()
            .filter(|(track, clip)| !track.state.locked && start <= clip.start && clip.end() <= end)
            .map(|(_, clip)| clip.id)
            .collect();
        (start < end).then(|| Self {
            base: base.clone(),
            scope,
            inside,
            start,
            end,
        })
    }

    pub const fn base(&self) -> &Timeline {
        &self.base
    }

    pub fn contains(&self, clip: ClipId) -> bool {
        self.inside.contains(&clip)
    }

    pub fn protects(&self, clip: ClipId) -> bool {
        !self.contains(clip)
            && shown(&self.base, self.scope).is_some_and(|before| before.clip(clip).is_some())
    }

    pub fn is_after(&self, clip: ClipId) -> bool {
        !self.contains(clip)
            && shown(&self.base, self.scope).is_some_and(|before| {
                before
                    .clip(clip)
                    .is_some_and(|(_, clip)| clip.start >= self.end)
            })
    }

    pub fn check(&self, after: &Timeline) -> Result<(), Trespass> {
        let before = shown(&self.base, self.scope).ok_or(Trespass::Whole)?;
        let shown = shown(after, self.scope).ok_or(Trespass::Whole)?;
        let same_tracks = before
            .tracks()
            .iter()
            .all(|track| has_same_header(track, shown.track(track.id)));
        if !same_tracks
            || before.canvas() != shown.canvas()
            || before.text_style() != shown.text_style()
        {
            return Err(Trespass::Whole);
        }
        let shift = self.check_clips(&before, &shown)?;
        self.check_new(&before, &shown, shift)?;
        self.check_markers(&before, &shown, shift)?;
        self.check_nested(&before, after)
    }

    fn check_clips(&self, before: &Timeline, after: &Timeline) -> Result<TimeCode, Trespass> {
        let found: HashMap<_, _> = after
            .clips()
            .map(|(track, clip)| (clip.id, (track.id, clip)))
            .collect();
        let mut shift = TimeCode::ZERO;
        let protected = before
            .clips()
            .filter(|(_, clip)| !self.inside.contains(&clip.id));
        for (track, clip) in protected {
            let (place, now) = found.get(&clip.id).ok_or(Trespass::Clip)?;
            let moved = now.start - clip.start;
            let is_same = *place == track.id
                && Clip {
                    start: clip.start,
                    ..(*now).clone()
                } == *clip;
            if !is_same {
                return Err(Trespass::Clip);
            }
            if moved != TimeCode::ZERO {
                let is_known = shift == TimeCode::ZERO || shift == moved;
                if !is_known || clip.start < self.end {
                    return Err(Trespass::Clip);
                }
                shift = moved;
            }
        }
        Ok(shift)
    }

    fn check_new(
        &self,
        before: &Timeline,
        after: &Timeline,
        shift: TimeCode,
    ) -> Result<(), Trespass> {
        let goes_on = before
            .clips()
            .any(|(_, clip)| !self.inside.contains(&clip.id) && clip.start >= self.end);
        let known: HashSet<_> = before
            .clips()
            .map(|(_, clip)| clip.id)
            .filter(|id| !self.inside.contains(id))
            .collect();
        let is_in_place =
            |clip: &Clip| clip.start >= self.start && (!goes_on || clip.end() <= self.end + shift);
        let mut changed = after.clips().filter(|(_, clip)| !known.contains(&clip.id));
        if changed.all(|(_, clip)| is_in_place(clip)) {
            Ok(())
        } else {
            Err(Trespass::Place)
        }
    }

    fn check_markers(
        &self,
        before: &Timeline,
        after: &Timeline,
        shift: TimeCode,
    ) -> Result<(), Trespass> {
        let is_kept = before.markers().iter().all(|marker| {
            after.markers().iter().any(|now| {
                let moved = now.at - marker.at;
                now.id == marker.id
                    && now.label == marker.label
                    && now.note == marker.note
                    && now.tint == marker.tint
                    && (moved == TimeCode::ZERO || marker.at >= self.end && moved == shift)
            })
        });
        if is_kept {
            Ok(())
        } else {
            Err(Trespass::Whole)
        }
    }

    fn check_nested(&self, before: &Timeline, after: &Timeline) -> Result<(), Trespass> {
        let (chosen, protected): (Vec<_>, Vec<_>) = before
            .clips()
            .map(|(_, clip)| clip)
            .partition(|clip| self.inside.contains(&clip.id));
        let mut open = reachable(&self.base, chosen.into_iter());
        for sequence in reachable(&self.base, protected.into_iter()) {
            open.remove(&sequence);
        }
        let is_kept = |sequence: &crate::timeline::Sequence| {
            Some(sequence.id()) == self.scope
                || open.contains(&sequence.id())
                || after.sequence(sequence.id()) == Some(sequence)
        };
        let same_outside = self.scope.is_none()
            || self.base.tracks() == after.tracks() && self.base.markers() == after.markers();
        if same_outside && self.base.sequences().iter().all(is_kept) {
            Ok(())
        } else {
            Err(Trespass::Nested)
        }
    }
}

#[cfg(test)]
mod tests;
