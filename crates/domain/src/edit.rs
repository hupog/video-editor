use crate::ids::{ClipId, LinkId, MarkerId, StyleId, TrackId};
use crate::time::{Speed, TimeCode};
use crate::timeline::{
    AssetCatalog, Canvas, Clip, ColorAdjust, Content, Marker, Sound, Timeline, Title, Track,
    TrackKind, TrackState, Transform, Transition, Violation, Word,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Strict,
    Overwrite,
    Insert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrimMode {
    Normal,
    Ripple,
    Roll,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditCommand {
    AddTrack {
        id: TrackId,
        kind: TrackKind,
        name: String,
        index: usize,
    },
    RemoveTrack {
        id: TrackId,
    },
    SetTrackState {
        id: TrackId,
        state: TrackState,
    },
    AddClips {
        clips: Vec<(TrackId, Clip)>,
        placement: Placement,
    },
    RemoveClips {
        clips: Vec<ClipId>,
        ripple: bool,
    },
    Split {
        clip: ClipId,
        at: TimeCode,
    },
    SplitAll {
        at: TimeCode,
    },
    Trim {
        clip: ClipId,
        edge: Edge,
        delta: TimeCode,
        mode: TrimMode,
    },
    Move {
        clips: Vec<ClipId>,
        delta: TimeCode,
        track: Option<TrackId>,
        placement: Placement,
    },
    Slip {
        clip: ClipId,
        delta: TimeCode,
    },
    Slide {
        clip: ClipId,
        delta: TimeCode,
    },
    CloseGap {
        track: TrackId,
        at: TimeCode,
    },
    SetSpeed {
        clip: ClipId,
        speed: Speed,
        ripple: bool,
    },
    SetDisabled {
        clips: Vec<ClipId>,
        disabled: bool,
    },
    SetTransform {
        clip: ClipId,
        transform: Transform,
    },
    SetColor {
        clip: ClipId,
        color: ColorAdjust,
    },
    SetSound {
        clip: ClipId,
        sound: Sound,
    },
    SetTransition {
        clip: ClipId,
        transition: Option<Transition>,
    },
    SetTitle {
        clip: ClipId,
        title: Title,
    },
    SetCaptionWords {
        clip: ClipId,
        words: Vec<Word>,
    },
    SetCaptionStyle {
        track: TrackId,
        style: StyleId,
    },
    SetLink {
        clips: Vec<ClipId>,
        link: Option<LinkId>,
    },
    SetCanvas {
        canvas: Canvas,
    },
    AddMarker {
        marker: Marker,
    },
    RemoveMarker {
        id: MarkerId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EditError {
    #[error("clip {0} does not exist")]
    UnknownClip(ClipId),
    #[error("track {0} does not exist")]
    UnknownTrack(TrackId),
    #[error("marker {0} does not exist")]
    UnknownMarker(MarkerId),
    #[error("track {0} is locked")]
    Locked(TrackId),
    #[error("the cut must be inside the clip")]
    CutOutsideClip,
    #[error("this edit needs an adjacent clip")]
    NoAdjacentClip,
    #[error("there is no gap at this position")]
    NoGap,
    #[error("this edit does not apply to this kind of clip")]
    NotApplicable,
    #[error(transparent)]
    Violation(#[from] Violation),
}

type Outcome = Result<(), EditError>;

pub fn apply(
    timeline: &Timeline,
    commands: &[EditCommand],
    assets: &AssetCatalog,
) -> Result<Timeline, EditError> {
    let mut draft = timeline.clone();
    for command in commands {
        draft.edit(command)?;
        draft.normalize();
        draft.validate(assets)?;
    }
    Ok(draft)
}

impl Timeline {
    fn edit(&mut self, command: &EditCommand) -> Outcome {
        match command {
            EditCommand::AddTrack {
                id,
                kind,
                name,
                index,
            } => {
                let position = (*index).min(self.tracks.len());
                self.tracks
                    .insert(position, Track::new(*id, *kind, name.as_str()));
                Ok(())
            }
            EditCommand::RemoveTrack { id } => {
                self.unlocked_track(*id)?;
                self.tracks.retain(|track| track.id != *id);
                Ok(())
            }
            EditCommand::SetTrackState { id, state } => {
                self.track_mut(*id)?.state = *state;
                Ok(())
            }
            EditCommand::AddClips { clips, placement } => self.place(clips.clone(), *placement),
            EditCommand::RemoveClips { clips, ripple } => self.remove(clips, *ripple),
            EditCommand::Split { clip, at } => {
                for id in self.linked(&[*clip])? {
                    self.split(id, *at)?;
                }
                Ok(())
            }
            EditCommand::SplitAll { at } => self.split_unlocked(*at),
            EditCommand::Trim {
                clip,
                edge,
                delta,
                mode,
            } => self.trim(*clip, *edge, *delta, *mode),
            EditCommand::Move {
                clips,
                delta,
                track,
                placement,
            } => self.shift_clips(clips, *delta, *track, *placement),
            EditCommand::Slip { clip, delta } => self.slip(*clip, *delta),
            EditCommand::Slide { clip, delta } => self.slide(*clip, *delta),
            EditCommand::CloseGap { track, at } => self.close_gap(*track, *at),
            EditCommand::SetSpeed {
                clip,
                speed,
                ripple,
            } => self.set_speed(*clip, *speed, *ripple),
            EditCommand::SetCanvas { canvas } => {
                self.canvas = *canvas;
                Ok(())
            }
            EditCommand::AddMarker { marker } => {
                self.markers.push(marker.clone());
                Ok(())
            }
            EditCommand::RemoveMarker { id } => {
                let position = self
                    .markers
                    .iter()
                    .position(|marker| marker.id == *id)
                    .ok_or(EditError::UnknownMarker(*id))?;
                self.markers.remove(position);
                Ok(())
            }
            _ => self.edit_properties(command),
        }
    }

    fn edit_properties(&mut self, command: &EditCommand) -> Outcome {
        match command {
            EditCommand::SetDisabled { clips, disabled } => {
                for id in clips {
                    self.clip_mut(*id)?.disabled = *disabled;
                }
            }
            EditCommand::SetTransform { clip, transform } => {
                self.clip_mut(*clip)?.transform = transform.clone();
            }
            EditCommand::SetColor { clip, color } => self.clip_mut(*clip)?.color = *color,
            EditCommand::SetSound { clip, sound } => self.clip_mut(*clip)?.sound = sound.clone(),
            EditCommand::SetTransition { clip, transition } => {
                self.clip_mut(*clip)?.transition_in = *transition;
            }
            EditCommand::SetTitle { clip, title } => match &mut self.clip_mut(*clip)?.content {
                Content::Title { title: current, .. } => *current = title.clone(),
                _ => return Err(EditError::NotApplicable),
            },
            EditCommand::SetCaptionWords { clip, words } => {
                match &mut self.clip_mut(*clip)?.content {
                    Content::Caption { words: current, .. } => current.clone_from(words),
                    _ => return Err(EditError::NotApplicable),
                }
            }
            EditCommand::SetCaptionStyle { track, style } => {
                for clip in &mut self.unlocked_track(*track)?.clips {
                    if let Content::Caption { style: current, .. } = &mut clip.content {
                        current.clone_from(style);
                    }
                }
            }
            EditCommand::SetLink { clips, link } => {
                for id in clips {
                    self.clip_mut(*id)?.link = *link;
                }
            }
            _ => return Err(EditError::NotApplicable),
        }
        Ok(())
    }

    fn track_mut(&mut self, id: TrackId) -> Result<&mut Track, EditError> {
        self.tracks
            .iter_mut()
            .find(|track| track.id == id)
            .ok_or(EditError::UnknownTrack(id))
    }

    fn unlocked_track(&mut self, id: TrackId) -> Result<&mut Track, EditError> {
        let track = self.track_mut(id)?;
        if track.state.locked {
            return Err(EditError::Locked(id));
        }
        Ok(track)
    }

    fn unlocked_tracks(&mut self) -> impl Iterator<Item = &mut Track> {
        self.tracks.iter_mut().filter(|track| !track.state.locked)
    }

    fn locate(&self, id: ClipId) -> Result<(TrackId, &Clip), EditError> {
        self.clip(id)
            .map(|(track, clip)| (track.id, clip))
            .ok_or(EditError::UnknownClip(id))
    }

    fn clip_mut(&mut self, id: ClipId) -> Result<&mut Clip, EditError> {
        let (track, _) = self.locate(id)?;
        self.unlocked_track(track)?
            .clips
            .iter_mut()
            .find(|clip| clip.id == id)
            .ok_or(EditError::UnknownClip(id))
    }

    fn linked(&self, ids: &[ClipId]) -> Result<Vec<ClipId>, EditError> {
        let mut result = Vec::new();
        let mut seen = HashSet::new();
        for id in ids {
            let (_, clip) = self.locate(*id)?;
            if seen.insert(*id) {
                result.push(*id);
            }
            if let Some(link) = clip.link {
                for (_, partner) in self.clips().filter(|(_, other)| other.link == Some(link)) {
                    if seen.insert(partner.id) {
                        result.push(partner.id);
                    }
                }
            }
        }
        Ok(result)
    }

    fn take(&mut self, id: ClipId) -> Result<(TrackId, Clip), EditError> {
        let (track_id, _) = self.locate(id)?;
        let track = self.unlocked_track(track_id)?;
        let position = track
            .clips
            .iter()
            .position(|clip| clip.id == id)
            .ok_or(EditError::UnknownClip(id))?;
        Ok((track_id, track.clips.remove(position)))
    }

    fn place(&mut self, clips: Vec<(TrackId, Clip)>, placement: Placement) -> Outcome {
        for (track, _) in &clips {
            self.unlocked_track(*track)?;
        }
        let start = clips.iter().map(|(_, clip)| clip.start).min();
        let end = clips.iter().map(|(_, clip)| clip.end()).max();
        let (Some(start), Some(end)) = (start, end) else {
            return Ok(());
        };
        if placement == Placement::Insert {
            self.split_unlocked(start)?;
            self.shift_from(start, end - start);
        }
        for (track, clip) in clips {
            let track = self.unlocked_track(track)?;
            if placement == Placement::Overwrite {
                carve(track, clip.start, clip.end())?;
            }
            track.clips.push(clip);
        }
        Ok(())
    }

    fn remove(&mut self, ids: &[ClipId], ripple: bool) -> Outcome {
        let mut gaps = Vec::new();
        for id in self.linked(ids)? {
            let (_, clip) = self.take(id)?;
            gaps.push((clip.start, clip.end()));
        }
        if ripple {
            gaps.sort_unstable();
            let mut merged: Vec<(TimeCode, TimeCode)> = Vec::new();
            for (start, end) in gaps {
                match merged.last_mut() {
                    Some(last) if start <= last.1 => last.1 = last.1.max(end),
                    _ => merged.push((start, end)),
                }
            }
            for (start, end) in merged.into_iter().rev() {
                self.collapse(start, end)?;
            }
        }
        Ok(())
    }

    fn collapse(&mut self, start: TimeCode, end: TimeCode) -> Outcome {
        for track in self.unlocked_tracks() {
            if track.kind == TrackKind::Caption {
                carve(track, start, end)?;
            }
        }
        self.shift_from(end, start - end);
        Ok(())
    }

    fn shift_from(&mut self, from: TimeCode, delta: TimeCode) {
        for track in self.unlocked_tracks() {
            for clip in track.clips.iter_mut().filter(|clip| clip.start >= from) {
                clip.start += delta;
            }
        }
        for marker in self.markers.iter_mut().filter(|marker| marker.at >= from) {
            marker.at += delta;
        }
    }

    fn split(&mut self, id: ClipId, at: TimeCode) -> Outcome {
        let (track, _) = self.locate(id)?;
        let track = self.unlocked_track(track)?;
        let clip = track
            .clips
            .iter_mut()
            .find(|clip| clip.id == id)
            .ok_or(EditError::UnknownClip(id))?;
        let right = split_clip(clip, at)?;
        track.clips.push(right);
        Ok(())
    }

    fn split_unlocked(&mut self, at: TimeCode) -> Outcome {
        for track in self.unlocked_tracks() {
            let mut added = Vec::new();
            for clip in &mut track.clips {
                if clip.start < at && at < clip.end() {
                    added.push(split_clip(clip, at)?);
                }
            }
            track.clips.extend(added);
        }
        Ok(())
    }

    fn trim(&mut self, id: ClipId, edge: Edge, delta: TimeCode, mode: TrimMode) -> Outcome {
        let ids = self.linked(&[id])?;
        let boundary = {
            let (_, clip) = self.locate(id)?;
            match edge {
                Edge::Start => clip.start,
                Edge::End => clip.end(),
            }
        };
        let ripple_from = self.locate(id)?.1.end();
        if mode == TrimMode::Roll {
            for id in &ids {
                self.roll_neighbour(*id, edge, boundary, delta)?;
            }
        }
        for id in &ids {
            let clip = self.clip_mut(*id)?;
            match (edge, mode) {
                (Edge::End, _) => clip.trim_end(delta),
                (Edge::Start, TrimMode::Ripple) => {
                    clip.trim_start(delta);
                    clip.start = clip.start - delta;
                }
                (Edge::Start, _) => clip.trim_start(delta),
            }
        }
        if mode == TrimMode::Ripple {
            let shift = match edge {
                Edge::Start => -delta,
                Edge::End => delta,
            };
            self.ripple_shift(ripple_from, shift, &ids)?;
        }
        Ok(())
    }

    fn ripple_shift(&mut self, from: TimeCode, shift: TimeCode, except: &[ClipId]) -> Outcome {
        if shift.is_negative() {
            for track in self.unlocked_tracks() {
                if track.kind == TrackKind::Caption
                    && !track.clips.iter().any(|clip| except.contains(&clip.id))
                {
                    carve(track, from + shift, from)?;
                }
            }
        }
        self.shift_from(from, shift);
        Ok(())
    }

    fn roll_neighbour(
        &mut self,
        id: ClipId,
        edge: Edge,
        boundary: TimeCode,
        delta: TimeCode,
    ) -> Outcome {
        let (track, _) = self.locate(id)?;
        let neighbour = self
            .unlocked_track(track)?
            .clips
            .iter_mut()
            .find(|clip| {
                clip.id != id
                    && match edge {
                        Edge::Start => clip.end() == boundary,
                        Edge::End => clip.start == boundary,
                    }
            })
            .ok_or(EditError::NoAdjacentClip)?;
        match edge {
            Edge::Start => neighbour.trim_end(delta),
            Edge::End => neighbour.trim_start(delta),
        }
        Ok(())
    }

    fn shift_clips(
        &mut self,
        ids: &[ClipId],
        delta: TimeCode,
        track: Option<TrackId>,
        placement: Placement,
    ) -> Outcome {
        let chosen: HashSet<_> = ids.iter().copied().collect();
        let mut moved = Vec::new();
        for id in self.linked(ids)? {
            let (origin, mut clip) = self.take(id)?;
            clip.start += delta;
            let destination = match track {
                Some(track) if chosen.contains(&id) => track,
                _ => origin,
            };
            moved.push((destination, clip));
        }
        self.place(moved, placement)
    }

    fn slip(&mut self, id: ClipId, delta: TimeCode) -> Outcome {
        for id in self.linked(&[id])? {
            match &mut self.clip_mut(id)?.content {
                Content::Asset { source_start, .. } => *source_start += delta,
                _ => return Err(EditError::NotApplicable),
            }
        }
        Ok(())
    }

    fn slide(&mut self, id: ClipId, delta: TimeCode) -> Outcome {
        for id in self.linked(&[id])? {
            let (_, clip) = self.locate(id)?;
            let (start, end) = (clip.start, clip.end());
            self.roll_neighbour(id, Edge::Start, start, delta)?;
            self.roll_neighbour(id, Edge::End, end, delta)?;
            self.clip_mut(id)?.start += delta;
        }
        Ok(())
    }

    fn close_gap(&mut self, id: TrackId, at: TimeCode) -> Outcome {
        let track = self.unlocked_track(id)?;
        if track.clip_at(at).is_some() {
            return Err(EditError::NoGap);
        }
        let next = track
            .clips
            .iter()
            .map(|clip| clip.start)
            .find(|start| *start > at)
            .ok_or(EditError::NoGap)?;
        let start = track
            .clips
            .iter()
            .map(Clip::end)
            .filter(|end| *end <= at)
            .max()
            .unwrap_or(TimeCode::ZERO);
        self.collapse(start, next)
    }

    fn set_speed(&mut self, id: ClipId, speed: Speed, ripple: bool) -> Outcome {
        let ids = self.linked(&[id])?;
        let before = self.locate(id)?.1.end();
        for id in &ids {
            let clip = self.clip_mut(*id)?;
            let Content::Asset { speed: current, .. } = &mut clip.content else {
                return Err(EditError::NotApplicable);
            };
            let source = current.timeline_to_source(clip.duration);
            *current = speed;
            clip.duration = speed.source_to_timeline(source);
        }
        if ripple {
            let shift = self.locate(id)?.1.end() - before;
            self.ripple_shift(before, shift, &ids)?;
        }
        Ok(())
    }
}

fn split_clip(clip: &mut Clip, at: TimeCode) -> Result<Clip, EditError> {
    if at <= clip.start || at >= clip.end() {
        return Err(EditError::CutOutsideClip);
    }
    let end = clip.end();
    let mut right = clip.clone();
    right.id = clip.id.split_at(at.ticks());
    right.link = clip.link.map(|link| link.split_at(at.ticks()));
    right.transition_in = None;
    right.sound.fade_in = TimeCode::ZERO;
    right.trim_start(at - clip.start);
    clip.sound.fade_out = TimeCode::ZERO;
    clip.trim_end(at - end);
    Ok(right)
}

fn carve(track: &mut Track, start: TimeCode, end: TimeCode) -> Outcome {
    let mut kept = Vec::with_capacity(track.clips.len() + 1);
    for mut clip in track.clips.drain(..) {
        if clip.end() <= start || clip.start >= end {
            kept.push(clip);
            continue;
        }
        if clip.end() > end {
            kept.push(split_clip(&mut clip, end)?);
        }
        if clip.start < start {
            let overrun = clip.end().min(end) - start;
            clip.trim_end(-overrun);
            clip.sound.fade_out = TimeCode::ZERO;
            kept.push(clip);
        }
    }
    track.clips = kept;
    Ok(())
}

#[cfg(test)]
mod tests;
