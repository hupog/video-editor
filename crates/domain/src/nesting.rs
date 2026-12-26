use crate::edit::{EditCommand, EditError, Outcome, Used, is_worth_keeping};
use crate::ids::{ClipId, LinkId, SequenceId, TrackId};
use crate::sound::SoundEffects;
use crate::time::{Speed, TimeCode, TimeRange};
use crate::timeline::{
    Clip, Content, SOURCE_TOLERANCE, Sequence, Timeline, Track, TrackKind, TrackState, Transition,
    Violation,
};
use std::collections::{HashMap, HashSet};

pub(crate) const MAX_DEPTH: usize = 4;
const MAX_CLIPS: usize = 10_000;
const SAME_GAIN: f32 = 0.001;

pub(crate) const fn opened(clip: &Clip) -> Option<SequenceId> {
    match clip.content {
        Content::Nested { sequence, .. } => Some(sequence),
        _ => None,
    }
}

fn nested_clips(tracks: &[Track]) -> impl Iterator<Item = (&Clip, SequenceId)> {
    let clips = tracks.iter().flat_map(|track| &track.clips);
    clips.filter_map(|clip| Some((clip, opened(clip)?)))
}

fn nested_size(tracks: &[Track], sizes: &HashMap<SequenceId, usize>) -> Option<usize> {
    nested_clips(tracks).try_fold(0_usize, |total, (_, sequence)| {
        Some(total.saturating_add(*sizes.get(&sequence)?))
    })
}

pub(crate) fn check_nesting(timeline: &Timeline) -> Result<(), Violation> {
    let mut known = HashSet::new();
    for sequence in &timeline.nested {
        if !known.insert(sequence.id) {
            return Err(Violation::Duplicate(*sequence.id.as_uuid()));
        }
    }
    let mut clips = timeline.scopes().flat_map(nested_clips);
    if let Some((clip, _)) = clips.find(|(_, sequence)| !known.contains(sequence)) {
        return Err(Violation::UnknownSequence(clip.id));
    }
    let mut sizes = HashMap::new();
    for _ in 0..MAX_DEPTH {
        let pending = timeline
            .nested
            .iter()
            .filter(|sequence| !sizes.contains_key(&sequence.id));
        let measured: Vec<_> = pending
            .filter_map(|sequence| {
                let own: usize = sequence.tracks.iter().map(|track| track.clips.len()).sum();
                let inner = nested_size(&sequence.tracks, &sizes)?;
                Some((sequence.id, own.saturating_add(inner)))
            })
            .collect();
        sizes.extend(measured);
    }
    if sizes.len() < timeline.nested.len() {
        return Err(Violation::NestedTooDeep);
    }
    let largest = sizes.values().copied().max().unwrap_or_default();
    let shown = nested_size(&timeline.tracks, &sizes).unwrap_or_default();
    if largest.max(shown) > MAX_CLIPS {
        return Err(Violation::NestedTooLarge);
    }
    Ok(())
}

struct Chosen {
    track: Track,
    is_off: bool,
}

fn is_audio(track: &Track) -> bool {
    track.kind == TrackKind::Audio
}

fn is_free(track: &Track, start: TimeCode, end: TimeCode) -> bool {
    let mut clips = track.clips.iter();
    clips.all(|clip| clip.end() <= start || clip.start >= end)
}

fn is_off(track: &Track, tracks: &[Track]) -> bool {
    if is_audio(track) {
        let solo = tracks.iter().any(|other| other.state.solo);
        track.state.muted || solo && !track.state.solo
    } else {
        track.state.hidden
    }
}

fn cut(clip: &Clip, range: TimeRange) -> Option<Clip> {
    if clip.end() <= range.start() || clip.start >= range.end() {
        return None;
    }
    let mut piece = clip.clone();
    if piece.end() > range.end() {
        piece
            .graphic
            .split(range.end() - piece.start, piece.duration);
        piece.trim_end(range.end() - piece.end());
        piece.sound.fade_out = TimeCode::ZERO;
    }
    if piece.start < range.start() {
        let hidden = range.start() - piece.start;
        piece.graphic = piece.graphic.split(hidden, piece.duration);
        piece.trim_start(hidden);
        piece.sound.fade_in = TimeCode::ZERO;
        piece.transition_in = None;
    }
    Some(piece).filter(is_worth_keeping)
}

fn placed(mut piece: Clip, holder: &Clip, from: TimeCode, used: &Used) -> Clip {
    piece.start = piece.start - from + holder.start;
    piece.disabled |= holder.disabled;
    while used.clips.contains(&piece.id) {
        piece.id = piece.id.within(holder.id);
    }
    while let Some(link) = piece.link.filter(|link| used.links.contains(link)) {
        piece.link = Some(link.split_at(holder.start.ticks()));
    }
    piece
}

impl EditCommand {
    #[must_use]
    pub fn inside(sequence: Option<SequenceId>, commands: Vec<Self>) -> Vec<Self> {
        match sequence {
            Some(sequence) if !commands.is_empty() => vec![Self::InNested { sequence, commands }],
            _ => commands,
        }
    }
}

impl Timeline {
    pub fn sequences(&self) -> &[Sequence] {
        &self.nested
    }

    pub fn sequence(&self, id: SequenceId) -> Option<&Sequence> {
        self.nested.iter().find(|sequence| sequence.id == id)
    }

    pub fn opened(&self, id: SequenceId) -> Option<Self> {
        self.sequence(id).map(|_| Self {
            nested: self.nested.clone(),
            paths: self.paths.clone(),
            ..self.only(id)
        })
    }

    pub(crate) fn only(&self, id: SequenceId) -> Self {
        let sequence = self.sequence(id);
        Self {
            id,
            canvas: self.canvas,
            tracks: sequence.map_or_else(Vec::new, |own| own.tracks.clone()),
            markers: sequence.map_or_else(Vec::new, |own| own.markers.clone()),
            text_style: self.text_style.clone(),
            nested: Vec::new(),
            unbranded: self.unbranded,
            paths: Vec::new(),
        }
    }

    pub fn sequence_with(&self, clip: ClipId) -> Option<SequenceId> {
        if self.clip(clip).is_some() {
            return None;
        }
        let holds = |sequence: &&Sequence| {
            let mut clips = sequence.tracks.iter().flat_map(|track| &track.clips);
            clips.any(|own| own.id == clip)
        };
        self.nested.iter().find(holds).map(Sequence::id)
    }

    #[must_use]
    pub fn unnested(&self) -> Self {
        let mut flat = self.clone();
        for track in &mut flat.tracks {
            track.state.locked = false;
        }
        let mut kept = Vec::new();
        let next = |own: &Self, kept: &[ClipId]| {
            let mut clips = nested_clips(&own.tracks).map(|(clip, _)| clip.id);
            clips.find(|clip| !kept.contains(clip))
        };
        while let Some(clip) = next(&flat, &kept) {
            if flat.unnest(clip).is_err() {
                kept.push(clip);
            }
        }
        flat.normalize();
        flat
    }

    fn nested_ends(&self) -> Vec<(ClipId, SequenceId, TimeCode)> {
        nested_clips(&self.tracks)
            .filter_map(|(clip, sequence)| Some((clip.id, sequence, clip.source_range()?.end())))
            .collect()
    }

    pub(crate) fn within_nested(&mut self, change: impl FnOnce(&mut Self) -> Outcome) -> Outcome {
        let before = self.nested_ends();
        change(self)?;
        for (clip, sequence, end) in self.nested_ends() {
            let same = before.iter().filter(|(_, other, _)| *other == sequence);
            let shown = same.map(|(.., end)| *end).max().unwrap_or_default();
            let length = self.sequence(sequence).map_or(end, Sequence::duration);
            if end > length.max(shown) + SOURCE_TOLERANCE {
                return Err(Violation::OutsideSource(clip).into());
            }
        }
        Ok(())
    }

    fn swap(&mut self, id: SequenceId) -> Outcome {
        let sequence = self
            .nested
            .iter_mut()
            .find(|sequence| sequence.id == id)
            .ok_or(EditError::UnknownSequence(id))?;
        std::mem::swap(&mut self.tracks, &mut sequence.tracks);
        std::mem::swap(&mut self.markers, &mut sequence.markers);
        Ok(())
    }

    pub(crate) fn edit_inside(&mut self, id: SequenceId, commands: &[EditCommand]) -> Outcome {
        self.swap(id)?;
        for command in commands {
            if matches!(command, EditCommand::InNested { .. }) {
                return Err(EditError::NotApplicable);
            }
            self.edit(command)?;
            self.normalize();
        }
        self.swap(id)
    }

    fn pick(&mut self, ids: &[ClipId]) -> Result<Vec<Chosen>, EditError> {
        let wanted: HashSet<_> = self.linked(ids)?.into_iter().collect();
        let tracks = self.tracks.iter();
        let off: Vec<_> = tracks.map(|track| is_off(track, &self.tracks)).collect();
        let mut chosen = Vec::new();
        for (track, is_off) in self.tracks.iter_mut().zip(off) {
            let (picked, kept): (Vec<_>, _) = std::mem::take(&mut track.clips)
                .into_iter()
                .partition(|clip| wanted.contains(&clip.id));
            track.clips = kept;
            if picked.is_empty() {
                continue;
            }
            if track.state.locked {
                return Err(EditError::Locked(track.id));
            }
            let track = Track {
                clips: picked,
                ..track.clone()
            };
            chosen.push(Chosen { track, is_off });
        }
        Ok(chosen)
    }

    pub(crate) fn nest(&mut self, ids: &[ClipId], sequence: SequenceId) -> Outcome {
        let mut chosen = self.pick(ids)?;
        let clips = || chosen.iter().flat_map(|own| &own.track.clips);
        let start = clips().map(|clip| clip.start).min();
        let end = clips().map(Clip::end).max();
        let (Some(start), Some(end)) = (start, end) else {
            return Err(EditError::NotApplicable);
        };
        for clip in chosen.iter_mut().flat_map(|own| &mut own.track.clips) {
            clip.start = clip.start - start;
        }
        let (mut sounds, mut pictures): (Vec<_>, Vec<_>) =
            chosen.into_iter().partition(|own| is_audio(&own.track));
        let is_linked = !sounds.is_empty() && !pictures.is_empty();
        for (group, name) in [(&mut pictures, "picture"), (&mut sounds, "sound")] {
            if group.is_empty() {
                continue;
            }
            let content = Content::Nested {
                sequence,
                source_start: TimeCode::ZERO,
                speed: Speed::NORMAL,
            };
            let id = ClipId::from_uuid(sequence.part(name));
            let mut clip = Clip::new(id, start, end - start, content);
            clip.link = is_linked.then(|| LinkId::from_uuid(sequence.part("link")));
            let track = self.room_for(group, &clip);
            clip.transition_in = self.transition_into(group, start, track);
            self.unlocked_track(track)?.clips.push(clip);
        }
        let groups = pictures.into_iter().chain(sounds);
        self.nested.push(Sequence {
            id: sequence,
            tracks: groups.map(|own| own.track).collect(),
            markers: Vec::new(),
        });
        Ok(())
    }

    fn room_for(&mut self, group: &mut [Chosen], clip: &Clip) -> TrackId {
        let audio = group.iter().any(|own| is_audio(&own.track));
        let kind = if audio {
            TrackKind::Audio
        } else {
            TrackKind::Video
        };
        let all_off = group.iter().all(|own| own.is_off);
        let is_alone = group.len() == 1;
        let fits = |own: &&Chosen| {
            own.track.kind == kind
                && own.is_off == all_off
                && (is_alone || own.track.state.effects.is_neutral())
                && self
                    .track(own.track.id)
                    .is_some_and(|track| is_free(track, clip.start, clip.end()))
        };
        let found = group.iter().find(fits).map(|own| &own.track);
        let keeps_effects = found.is_none() || !is_alone;
        let (id, gain_db) = if let Some(track) = found {
            (track.id, track.state.gain_db)
        } else {
            let id = TrackId::from_uuid(*clip.id.within(clip.id).as_uuid());
            let solo = audio && !all_off && self.tracks.iter().any(|track| track.state.solo);
            let mut track = Track::new(id, kind, if audio { "A" } else { "V" });
            track.state.hidden = !audio && all_off;
            track.state.muted = audio && all_off;
            track.state.solo = solo;
            let highest = self.tracks.iter().rposition(|track| {
                track.kind == kind && group.iter().any(|own| own.track.id == track.id)
            });
            let index = highest.map_or(self.tracks.len(), |index| index + 1);
            self.tracks.insert(index, track);
            (id, 0.0)
        };
        for own in group {
            own.track.state = TrackState {
                hidden: !audio && own.is_off && !all_off,
                muted: audio && own.is_off && !all_off,
                gain_db: own.track.state.gain_db - gain_db,
                effects: if keeps_effects {
                    own.track.state.effects
                } else {
                    SoundEffects::default()
                },
                ..TrackState::default()
            };
        }
        id
    }

    fn transition_into(
        &self,
        group: &mut [Chosen],
        start: TimeCode,
        track: TrackId,
    ) -> Option<Transition> {
        let outer = self.track(track)?;
        if !outer.clips.iter().any(|other| other.end() == start) {
            return None;
        }
        let own = group.iter_mut().find(|own| own.track.id == track)?;
        let mut clips = own.track.clips.iter_mut();
        let first = clips.find(|clip| clip.start == TimeCode::ZERO)?;
        first.transition_in.take()
    }

    pub(crate) fn unnest(&mut self, id: ClipId) -> Outcome {
        let holder = self.locate(id)?.1;
        let sequence = opened(holder)
            .filter(|_| holder.pace.is_steady())
            .ok_or(EditError::NotApplicable)?;
        let mut parts = self.linked(&[id])?;
        parts.retain(|part| self.clip(*part).and_then(|(_, clip)| opened(clip)) == Some(sequence));
        let holders = self.scopes().flat_map(nested_clips);
        let is_used = holders.filter(|(_, other)| *other == sequence).count() > parts.len();
        let mut used = self.used();
        if is_used {
            used.clips.extend(self.only(sequence).used().clips);
        }
        for part in parts {
            self.spread(part, &used)?;
        }
        if !is_used {
            self.nested.retain(|own| own.id != sequence);
        }
        Ok(())
    }

    fn spread(&mut self, id: ClipId, used: &Used) -> Outcome {
        let (holder, clip) = self.take(id)?;
        let (Some(sequence), Some(range)) = (opened(&clip), clip.source_range()) else {
            return Err(EditError::NotApplicable);
        };
        let inner = self
            .sequence(sequence)
            .ok_or(EditError::UnknownSequence(sequence))?
            .tracks
            .clone();
        let holder = self
            .track(holder)
            .map(|track| Holder {
                id: track.id,
                state: track.state,
                is_off: is_off(track, &self.tracks),
                is_audio: is_audio(track),
            })
            .ok_or(EditError::UnknownTrack(holder))?;
        let mut below = holder.id;
        for track in &inner {
            if is_audio(track) != holder.is_audio {
                continue;
            }
            let mut pieces: Vec<_> = track
                .clips
                .iter()
                .filter_map(|own| cut(own, range))
                .map(|piece| placed(piece, &clip, range.start(), used))
                .collect();
            if let Some(first) = pieces.first_mut()
                && first.start == clip.start
                && track.id == holder.id
            {
                first.transition_in = first.transition_in.or(clip.transition_in);
            }
            if !pieces.is_empty() {
                let wanted = holder.combined(track, is_off(track, &inner));
                below = self.room_to_spread(&wanted, &pieces, below, clip.id);
                self.unlocked_track(below)?.clips.append(&mut pieces);
            }
        }
        Ok(())
    }

    fn room_to_spread(
        &mut self,
        wanted: &Track,
        pieces: &[Clip],
        below: TrackId,
        clip: ClipId,
    ) -> TrackId {
        let off = wanted.state.muted || wanted.state.hidden;
        let same_effects = |own: &Track| own.state.effects == wanted.state.effects;
        let fits = |own: &&Track| {
            let same_gain = (own.state.gain_db - wanted.state.gain_db).abs() < SAME_GAIN;
            own.kind == wanted.kind
                && !own.state.locked
                && is_off(own, &self.tracks) == off
                && (off || !is_audio(own) || same_gain && same_effects(own))
                && pieces
                    .iter()
                    .all(|piece| is_free(own, piece.start, piece.end()))
        };
        if let Some(own) = self.track(wanted.id).filter(fits) {
            return own.id;
        }
        let mut id = wanted.id;
        while self.track(id).is_some() {
            id = id.within(clip);
        }
        let position = self.tracks.iter().position(|track| track.id == below);
        let index = position.map_or(self.tracks.len(), |position| position + 1);
        self.tracks.insert(
            index,
            Track {
                id,
                ..wanted.clone()
            },
        );
        id
    }
}

struct Holder {
    id: TrackId,
    state: TrackState,
    is_off: bool,
    is_audio: bool,
}

impl Holder {
    fn combined(&self, track: &Track, is_off: bool) -> Track {
        let is_off = self.is_off || is_off;
        let mut combined = Track::new(track.id, track.kind, track.name.as_str());
        combined.state = TrackState {
            muted: self.is_audio && is_off,
            hidden: !self.is_audio && is_off,
            solo: self.state.solo,
            gain_db: self.state.gain_db + track.state.gain_db,
            locked: false,
            effects: if track.state.effects.is_neutral() {
                self.state.effects
            } else {
                track.state.effects
            },
        };
        combined
    }
}

#[cfg(test)]
mod tests;
