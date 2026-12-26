use crate::edit::{EditCommand, EditError, apply};
use crate::ids::{ClipId, SequenceId, TrackId};
use crate::nesting::check_nesting;
use crate::steady::CameraPath;
use crate::timeline::{
    AssetCatalog, Canvas, Clip, Marker, Sequence, TextStyle, Timeline, Track, TrackKind, TrackState,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Revision(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct TrackHeader {
    id: TrackId,
    kind: TrackKind,
    name: String,
    state: TrackState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Header {
    id: SequenceId,
    canvas: Canvas,
    tracks: Vec<TrackHeader>,
    markers: Vec<Marker>,
    #[serde(default)]
    text_style: TextStyle,
    #[serde(default)]
    unbranded: bool,
}

impl Header {
    fn of(timeline: &Timeline) -> Self {
        Self {
            id: timeline.id,
            canvas: timeline.canvas,
            tracks: timeline
                .tracks
                .iter()
                .map(|track| TrackHeader {
                    id: track.id,
                    kind: track.kind,
                    name: track.name.clone(),
                    state: track.state,
                })
                .collect(),
            markers: timeline.markers.clone(),
            text_style: timeline.text_style.clone(),
            unbranded: timeline.unbranded,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    header: Option<Header>,
    upserts: Vec<(TrackId, Clip)>,
    removals: Vec<ClipId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    nested: Vec<(SequenceId, Delta)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dropped: Vec<SequenceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paths: Option<Vec<Arc<CameraPath>>>,
}

impl Delta {
    pub fn between(from: &Timeline, to: &Timeline) -> Self {
        let before: HashMap<_, _> = from
            .clips()
            .map(|(track, clip)| (clip.id, (track.id, clip)))
            .collect();
        let kept: HashSet<_> = to.clips().map(|(_, clip)| clip.id).collect();
        let header = Header::of(to);
        Self {
            header: (header != Header::of(from)).then_some(header),
            upserts: to
                .clips()
                .filter(|(track, clip)| before.get(&clip.id) != Some(&(track.id, *clip)))
                .map(|(track, clip)| (track.id, clip.clone()))
                .collect(),
            removals: from
                .clips()
                .map(|(_, clip)| clip.id)
                .filter(|id| !kept.contains(id))
                .collect(),
            nested: to
                .nested
                .iter()
                .filter(|sequence| from.sequence(sequence.id) != Some(sequence))
                .map(|sequence| sequence.id)
                .map(|id| (id, Self::between(&from.only(id), &to.only(id))))
                .collect(),
            dropped: from
                .nested
                .iter()
                .map(|sequence| sequence.id)
                .filter(|id| to.sequence(*id).is_none())
                .collect(),
            paths: (from.paths != to.paths).then(|| to.paths.clone()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.header.is_none()
            && self.upserts.is_empty()
            && self.removals.is_empty()
            && self.nested.is_empty()
            && self.dropped.is_empty()
            && self.paths.is_none()
    }

    #[must_use]
    pub fn apply_to(&self, timeline: &Timeline) -> Timeline {
        let replaced: HashSet<_> = self
            .upserts
            .iter()
            .map(|(_, clip)| clip.id)
            .chain(self.removals.iter().copied())
            .collect();
        let mut clips: HashMap<TrackId, Vec<Clip>> = HashMap::new();
        for (track, clip) in timeline.clips() {
            if !replaced.contains(&clip.id) {
                clips.entry(track.id).or_default().push(clip.clone());
            }
        }
        for (track, clip) in &self.upserts {
            clips.entry(*track).or_default().push(clip.clone());
        }
        let is_kept = |sequence: &&Sequence| {
            let changed = self.nested.iter().any(|(id, _)| *id == sequence.id);
            !changed && !self.dropped.contains(&sequence.id)
        };
        let changed = self.nested.iter().map(|(id, delta)| {
            let sequence = delta.apply_to(&timeline.only(*id));
            Sequence {
                id: *id,
                tracks: sequence.tracks,
                markers: sequence.markers,
            }
        });
        let kept = timeline.nested.iter().filter(is_kept).cloned();
        let nested = kept.chain(changed).collect();
        let header = self.header.clone().unwrap_or_else(|| Header::of(timeline));
        let mut result = Timeline {
            id: header.id,
            canvas: header.canvas,
            markers: header.markers,
            text_style: header.text_style,
            unbranded: header.unbranded,
            tracks: header
                .tracks
                .into_iter()
                .map(|track| Track {
                    clips: clips.remove(&track.id).unwrap_or_default(),
                    id: track.id,
                    kind: track.kind,
                    name: track.name,
                    state: track.state,
                })
                .collect(),
            nested,
            paths: self.paths.clone().unwrap_or_else(|| timeline.paths.clone()),
        };
        result.normalize();
        result
    }
}

#[derive(Clone, Debug)]
struct Step {
    forward: Delta,
    backward: Delta,
}

#[derive(Clone, Debug)]
pub struct History {
    timeline: Arc<Timeline>,
    revision: Revision,
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl History {
    pub fn new(timeline: Timeline, revision: Revision) -> Self {
        Self {
            timeline: Arc::new(timeline),
            revision,
            done: Vec::new(),
            undone: Vec::new(),
        }
    }

    pub fn restore(
        timeline: Timeline,
        revision: Revision,
        steps: Vec<(Delta, Delta)>,
        cursor: usize,
    ) -> Self {
        let mut done: Vec<_> = steps
            .into_iter()
            .map(|(forward, backward)| Step { forward, backward })
            .collect();
        let mut undone = done.split_off(cursor.min(done.len()));
        undone.reverse();
        Self {
            timeline: Arc::new(timeline),
            revision,
            done,
            undone,
        }
    }

    pub fn timeline(&self) -> &Arc<Timeline> {
        &self.timeline
    }

    pub const fn revision(&self) -> Revision {
        self.revision
    }

    pub const fn cursor(&self) -> usize {
        self.done.len()
    }

    pub const fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub const fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn apply(
        &mut self,
        commands: &[EditCommand],
        assets: &AssetCatalog,
    ) -> Result<Option<(Delta, Delta)>, EditError> {
        let next = apply(&self.timeline, commands, assets)?;
        let forward = Delta::between(&self.timeline, &next);
        if forward.is_empty() {
            return Ok(None);
        }
        let backward = Delta::between(&next, &self.timeline);
        self.done.push(Step {
            forward: forward.clone(),
            backward: backward.clone(),
        });
        self.undone.clear();
        self.advance(next);
        Ok(Some((forward, backward)))
    }

    pub fn undo(&mut self) -> bool {
        self.step(
            |own| (&mut own.done, &mut own.undone),
            |step| &step.backward,
        )
    }

    pub fn redo(&mut self) -> bool {
        self.step(|own| (&mut own.undone, &mut own.done), |step| &step.forward)
    }

    fn step(
        &mut self,
        stacks: fn(&mut Self) -> (&mut Vec<Step>, &mut Vec<Step>),
        delta: fn(&Step) -> &Delta,
    ) -> bool {
        let Some(step) = stacks(self).0.pop() else {
            return false;
        };
        let next = delta(&step).apply_to(&self.timeline);
        if check_nesting(&next).is_err() || next.check_paths().is_err() {
            stacks(self).0.push(step);
            return false;
        }
        stacks(self).1.push(step);
        self.advance(next);
        true
    }

    fn advance(&mut self, timeline: Timeline) {
        self.timeline = Arc::new(timeline);
        self.revision = Revision(self.revision.0 + 1);
    }
}
