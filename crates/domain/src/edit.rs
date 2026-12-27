use crate::color::{CameraLog, ColorStep};
use crate::effects::{BlendMode, Effect};
use crate::graphics::{Graphic, Shape};
use crate::ids::{AssetId, ClipId, GroupId, LinkId, MarkerId, SequenceId, StyleId, TrackId};
use crate::pace::Pace;
use crate::steady::CameraPath;
use crate::time::{Speed, TimeCode};
use crate::timeline::{
    AssetCatalog, Canvas, Clip, ColorAdjust, Content, LONGEST_EDIT, Lut, Marker, Mask, Sound,
    TextStyle, Timeline, Tint, Title, Track, TrackKind, TrackState, Transform, Transition,
    Violation, Word,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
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
    SetLut {
        clip: ClipId,
        lut: Option<Lut>,
    },
    SetMask {
        clip: ClipId,
        mask: Option<Mask>,
    },
    SetSound {
        clip: ClipId,
        sound: Sound,
    },
    SetTransition {
        clip: ClipId,
        transition: Option<Transition>,
    },
    SetEffects {
        clip: ClipId,
        effects: Vec<Effect>,
    },
    SetBlend {
        clip: ClipId,
        blend: BlendMode,
    },
    SetColorSteps {
        clip: ClipId,
        steps: Vec<ColorStep>,
    },
    SetCamera {
        clip: ClipId,
        camera: CameraLog,
    },
    SetTitle {
        clip: ClipId,
        title: Title,
    },
    SetCaptionWords {
        clip: ClipId,
        words: Vec<Word>,
    },
    ClearCaptions {
        start: TimeCode,
        end: TimeCode,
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
    SetTextStyle {
        style: TextStyle,
    },
    AddMarker {
        marker: Marker,
    },
    RemoveMarker {
        id: MarkerId,
    },
    Nest {
        clips: Vec<ClipId>,
        sequence: SequenceId,
    },
    Unnest {
        clip: ClipId,
    },
    InNested {
        sequence: SequenceId,
        commands: Vec<EditCommand>,
    },
    SetBranded {
        branded: bool,
    },
    SetPace {
        clip: ClipId,
        speed: Speed,
        pace: Pace,
        ripple: bool,
    },
    Freeze {
        clip: ClipId,
        at: TimeCode,
        duration: TimeCode,
    },
    ClearRange {
        start: TimeCode,
        end: TimeCode,
        ripple: bool,
    },
    CloseGaps {
        track: Option<TrackId>,
    },
    SetSource {
        clip: ClipId,
        asset: AssetId,
        source_start: TimeCode,
    },
    SetGroup {
        clips: Vec<ClipId>,
        group: Option<GroupId>,
    },
    SetClipName {
        clip: ClipId,
        name: Option<String>,
    },
    SetClipTint {
        clips: Vec<ClipId>,
        tint: Option<Tint>,
    },
    SetMarker {
        marker: Marker,
    },
    Restore {
        timeline: Box<Timeline>,
    },
    SetGraphic {
        clip: ClipId,
        graphic: Graphic,
    },
    SetShape {
        clip: ClipId,
        shape: Shape,
    },
    Stabilise {
        clip: ClipId,
        strength: Option<f32>,
        path: Option<Arc<CameraPath>>,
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
    #[error("nested sequence {0} does not exist")]
    UnknownSequence(SequenceId),
    #[error("a marker must be in the first 24 hours")]
    MarkerOutside,
    #[error("this edit does not apply to this kind of clip")]
    NotApplicable,
    #[error("the start is after the end")]
    EmptyRange,
    #[error("the linked clips do not share their edges and speed")]
    UnevenLink,
    #[error("a title can have at most {0} characters")]
    LongTitle(usize),
    #[error("a caption can have at most {0} characters")]
    LongCaption(usize),
    #[error("a name can have at most {0} characters")]
    LongName(usize),
    #[error("a note can have at most {0} characters")]
    LongNote(usize),
    #[error("a variable speed can have at most {0} points")]
    LongRamp(usize),
    #[error(transparent)]
    Violation(#[from] Violation),
}

pub(crate) type Outcome = Result<(), EditError>;

pub fn apply(
    timeline: &Timeline,
    commands: &[EditCommand],
    assets: &AssetCatalog,
) -> Result<Timeline, EditError> {
    let mut draft = timeline.clone();
    for command in commands {
        timeline.accepts(command)?;
        draft.edit(command)?;
        draft.normalize();
        draft.validate(assets)?;
    }
    Ok(draft)
}

impl Timeline {
    pub(crate) fn edit(&mut self, command: &EditCommand) -> Outcome {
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
                let used = self.used();
                for id in self.linked(&[*clip])? {
                    self.split(id, *at, &used)?;
                }
                Ok(())
            }
            EditCommand::SplitAll { at } => self.split_unlocked(*at),
            EditCommand::Trim {
                clip,
                edge,
                delta,
                mode,
            } => self.within_nested(|draft| draft.trim(*clip, *edge, *delta, *mode)),
            EditCommand::Move {
                clips,
                delta,
                track,
                placement,
            } => self.shift_clips(clips, *delta, *track, *placement),
            EditCommand::Slip { clip, delta } => {
                self.within_nested(|draft| draft.slip(*clip, *delta))
            }
            EditCommand::Slide { clip, delta } => {
                self.within_nested(|draft| draft.slide(*clip, *delta))
            }
            EditCommand::CloseGap { track, at } => self.close_gap(*track, *at),
            EditCommand::SetSpeed {
                clip,
                speed,
                ripple,
            } => self.set_speed(*clip, *speed, *ripple),
            EditCommand::ClearCaptions { start, end } => self.carve_captions(*start, *end, &[]),
            EditCommand::SetTextStyle { style } => {
                self.text_style.clone_from(style);
                Ok(())
            }
            EditCommand::SetBranded { branded } => {
                self.unbranded = !branded;
                Ok(())
            }
            EditCommand::SetCanvas { canvas } => {
                self.canvas = *canvas;
                Ok(())
            }
            EditCommand::AddMarker { marker } => {
                if !(TimeCode::ZERO..=LONGEST_EDIT).contains(&marker.at) {
                    return Err(EditError::MarkerOutside);
                }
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
            EditCommand::Nest { clips, sequence } => self.nest(clips, *sequence),
            EditCommand::Unnest { clip } => self.unnest(*clip),
            EditCommand::InNested { sequence, commands } => self.edit_inside(*sequence, commands),
            EditCommand::Stabilise {
                clip,
                strength,
                path,
            } => self.stabilise(*clip, *strength, path.as_ref()),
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
            EditCommand::SetLut { clip, lut } => self.clip_mut(*clip)?.lut.clone_from(lut),
            EditCommand::SetMask { clip, mask } => self.clip_mut(*clip)?.mask.clone_from(mask),
            EditCommand::SetSound { clip, sound } => self.clip_mut(*clip)?.sound = sound.clone(),
            EditCommand::SetTransition { clip, transition } => {
                self.clip_mut(*clip)?.transition_in = *transition;
            }
            EditCommand::SetEffects { clip, effects } => {
                self.clip_mut(*clip)?.effects.clone_from(effects);
            }
            EditCommand::SetBlend { clip, blend } => self.clip_mut(*clip)?.blend = *blend,
            EditCommand::SetColorSteps { clip, steps } => {
                self.clip_mut(*clip)?.color_steps.clone_from(steps);
            }
            EditCommand::SetCamera { clip, camera } => self.clip_mut(*clip)?.camera = *camera,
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
            EditCommand::SetGraphic { clip, graphic } => {
                let clip = self.clip_mut(*clip)?;
                match &clip.content {
                    Content::Title { .. } | Content::Caption { .. } | Content::Shape { .. } => {
                        clip.graphic = graphic.clone();
                    }
                    _ => return Err(EditError::NotApplicable),
                }
            }
            EditCommand::SetShape { clip, shape } => match &mut self.clip_mut(*clip)?.content {
                Content::Shape { shape: current } => current.clone_from(shape),
                _ => return Err(EditError::NotApplicable),
            },
            _ => return self.edit_montage(command),
        }
        Ok(())
    }

    fn track_mut(&mut self, id: TrackId) -> Result<&mut Track, EditError> {
        self.tracks
            .iter_mut()
            .find(|track| track.id == id)
            .ok_or(EditError::UnknownTrack(id))
    }

    pub(crate) fn unlocked_track(&mut self, id: TrackId) -> Result<&mut Track, EditError> {
        let track = self.track_mut(id)?;
        if track.state.locked {
            return Err(EditError::Locked(id));
        }
        Ok(track)
    }

    pub(crate) fn unlocked_tracks(&mut self) -> impl Iterator<Item = &mut Track> {
        self.tracks.iter_mut().filter(|track| !track.state.locked)
    }

    pub(crate) fn locate(&self, id: ClipId) -> Result<(TrackId, &Clip), EditError> {
        self.clip(id)
            .map(|(track, clip)| (track.id, clip))
            .ok_or(EditError::UnknownClip(id))
    }

    pub(crate) fn clip_mut(&mut self, id: ClipId) -> Result<&mut Clip, EditError> {
        let (track, _) = self.locate(id)?;
        self.unlocked_track(track)?
            .clips
            .iter_mut()
            .find(|clip| clip.id == id)
            .ok_or(EditError::UnknownClip(id))
    }

    pub(crate) fn linked(&self, ids: &[ClipId]) -> Result<Vec<ClipId>, EditError> {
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

    pub(crate) fn take(&mut self, id: ClipId) -> Result<(TrackId, Clip), EditError> {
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
        let used = self.used();
        let mut divided = Vec::new();
        for (track, clip) in clips {
            let track = self.unlocked_track(track)?;
            if placement == Placement::Overwrite {
                divided.extend(carve(track, clip.start, clip.end(), &used)?);
            }
            track.clips.push(clip);
        }
        self.unlink_uneven(&divided);
        Ok(())
    }

    pub(crate) fn used(&self) -> Used {
        Used {
            clips: self.clips().map(|(_, clip)| clip.id).collect(),
            links: self.clips().filter_map(|(_, clip)| clip.link).collect(),
        }
    }

    pub(crate) fn unlink_uneven(&mut self, divided: &[(LinkId, LinkId)]) {
        for (left, right) in divided {
            let tracks = |link: LinkId| -> HashSet<TrackId> {
                self.clips()
                    .filter(|(_, clip)| clip.link == Some(link))
                    .map(|(track, _)| track.id)
                    .collect()
            };
            if tracks(*left) == tracks(*right) {
                continue;
            }
            for clip in self.unlocked_tracks().flat_map(|track| &mut track.clips) {
                if clip.link == Some(*left) || clip.link == Some(*right) {
                    clip.link = None;
                }
            }
        }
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

    pub(crate) fn collapse(&mut self, start: TimeCode, end: TimeCode) -> Outcome {
        self.carve_captions(start, end, &[])?;
        self.shift_from(end, start - end);
        Ok(())
    }

    fn carve_captions(&mut self, start: TimeCode, end: TimeCode, except: &[ClipId]) -> Outcome {
        let used = self.used();
        for track in self.unlocked_tracks() {
            if track.kind == TrackKind::Caption
                && !track.clips.iter().any(|clip| except.contains(&clip.id))
            {
                carve(track, start, end, &used)?;
            }
        }
        Ok(())
    }

    pub(crate) fn shift_from(&mut self, from: TimeCode, delta: TimeCode) {
        for track in self.unlocked_tracks() {
            for clip in track.clips.iter_mut().filter(|clip| clip.start >= from) {
                clip.start += delta;
            }
        }
        for marker in self.markers.iter_mut().filter(|marker| marker.at >= from) {
            marker.at += delta;
        }
    }

    pub(crate) fn split(&mut self, id: ClipId, at: TimeCode, used: &Used) -> Outcome {
        let (track, _) = self.locate(id)?;
        let track = self.unlocked_track(track)?;
        let clip = track
            .clips
            .iter_mut()
            .find(|clip| clip.id == id)
            .ok_or(EditError::UnknownClip(id))?;
        let right = split_clip(clip, at, used)?;
        track.clips.push(right);
        Ok(())
    }

    fn split_unlocked(&mut self, at: TimeCode) -> Outcome {
        let used = self.used();
        for track in self.unlocked_tracks() {
            let mut added = Vec::new();
            for clip in &mut track.clips {
                if clip.start < at && at < clip.end() {
                    added.push(split_clip(clip, at, &used)?);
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
        match (mode, edge) {
            (TrimMode::Ripple, Edge::Start) => self.ripple_start(boundary, delta, &ids),
            (TrimMode::Ripple, Edge::End) => self.ripple_end(ripple_from, delta, &ids),
            _ => Ok(()),
        }
    }

    fn ripple_start(&mut self, start: TimeCode, delta: TimeCode, trimmed: &[ClipId]) -> Outcome {
        let from = start + delta.max(TimeCode::ZERO);
        if delta > TimeCode::ZERO {
            self.carve_captions(start, from, trimmed)?;
        }
        for track in self.unlocked_tracks() {
            let captions = track.kind == TrackKind::Caption;
            for clip in &mut track.clips {
                let follows =
                    clip.start > from || clip.start == from && (captions || delta > TimeCode::ZERO);
                if follows && !trimmed.contains(&clip.id) {
                    clip.start = clip.start - delta;
                }
            }
        }
        for marker in self.markers.iter_mut().filter(|marker| marker.at >= from) {
            marker.at = marker.at - delta;
        }
        Ok(())
    }

    fn ripple_end(&mut self, from: TimeCode, shift: TimeCode, trimmed: &[ClipId]) -> Outcome {
        if shift.is_negative() {
            self.carve_captions(from + shift, from, trimmed)?;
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
        let ids = &self.grouped(ids)?;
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
            if !self.clip_mut(id)?.slip(delta) {
                return Err(EditError::NotApplicable);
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
        self.repace(id, &ids, ripple, |clip| clip.change_speed(speed))
    }

    pub(crate) fn speaks(&self, ids: &[ClipId]) -> bool {
        let on = |kind| {
            self.clips()
                .any(|(track, clip)| track.kind == kind && ids.contains(&clip.id))
        };
        on(TrackKind::Video) && on(TrackKind::Audio)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Used {
    pub(crate) clips: HashSet<ClipId>,
    pub(crate) links: HashSet<LinkId>,
}

impl Used {
    pub(crate) fn split_clip(&self, id: ClipId, at: TimeCode) -> ClipId {
        let mut next = id.split_at(at.ticks());
        while self.clips.contains(&next) {
            next = next.split_at(at.ticks());
        }
        next
    }

    fn split_link(&self, link: LinkId, at: TimeCode) -> LinkId {
        let mut next = link.split_at(at.ticks());
        while self.links.contains(&next) {
            next = next.split_at(at.ticks());
        }
        next
    }
}

pub(crate) fn split_clip(clip: &mut Clip, at: TimeCode, used: &Used) -> Result<Clip, EditError> {
    if at <= clip.start || at >= clip.end() {
        return Err(EditError::CutOutsideClip);
    }
    let end = clip.end();
    let mut right = clip.clone();
    right.id = used.split_clip(clip.id, at);
    right.link = clip.link.map(|link| used.split_link(link, at));
    right.transition_in = None;
    right.sound.fade_in = TimeCode::ZERO;
    right.graphic = clip.graphic.split(at - clip.start, clip.duration);
    right.trim_start(at - clip.start);
    clip.sound.fade_out = TimeCode::ZERO;
    clip.trim_end(at - end);
    Ok(right)
}

pub(crate) fn is_worth_keeping(piece: &Clip) -> bool {
    !matches!(&piece.content, Content::Caption { words, .. } if words.is_empty())
}

pub(crate) fn carve(
    track: &mut Track,
    start: TimeCode,
    end: TimeCode,
    used: &Used,
) -> Result<Vec<(LinkId, LinkId)>, EditError> {
    let mut kept = Vec::with_capacity(track.clips.len() + 1);
    let mut divided = Vec::new();
    for mut clip in track.clips.drain(..) {
        if clip.end() <= start || clip.start >= end {
            kept.push(clip);
            continue;
        }
        if clip.end() > end {
            let right = split_clip(&mut clip, end, used)?;
            if clip.start < start {
                divided.extend(clip.link.zip(right.link));
            }
            kept.extend(Some(right).filter(is_worth_keeping));
        }
        if clip.start < start {
            let overrun = clip.end().min(end) - start;
            clip.graphic.split(start - clip.start, clip.duration);
            clip.trim_end(-overrun);
            clip.sound.fade_out = TimeCode::ZERO;
            kept.extend(Some(clip).filter(is_worth_keeping));
        }
    }
    track.clips = kept;
    Ok(divided)
}

#[cfg(test)]
pub(crate) mod tests;
