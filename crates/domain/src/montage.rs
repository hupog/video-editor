use crate::edit::{EditCommand, EditError, Outcome, carve, is_worth_keeping, split_clip};
use crate::ids::{ClipId, TrackId};
use crate::pace::{Direction, Pace, Remap};
use crate::time::{Speed, TimeCode};
use crate::timeline::{Clip, Content, LONGEST_EDIT, Timeline, Track, TrackKind, validate_tracks};
use std::collections::HashSet;

type Span = (TimeCode, TimeCode);

fn gaps(spans: impl Iterator<Item = Span>) -> Vec<Span> {
    let mut spans: Vec<_> = spans.collect();
    spans.sort_unstable();
    let mut gaps = Vec::new();
    let mut reached = TimeCode::ZERO;
    for (start, end) in spans {
        if start > reached {
            gaps.push((reached, start));
        }
        reached = reached.max(end);
    }
    gaps
}

fn spans(track: &Track) -> impl Iterator<Item = Span> + '_ {
    track.clips.iter().map(|clip| (clip.start, clip.end()))
}

fn mirror_words(clip: &mut Clip, moved: &Remap, holder_start: TimeCode) {
    let old = clip.start - holder_start;
    let (start, end) = moved.span(old, old + clip.duration);
    clip.start = holder_start + start;
    clip.duration = end - start;
    if let Content::Caption { words, .. } = &mut clip.content {
        for word in words.iter_mut() {
            let (from, to) = moved.span(old + word.start, old + word.end);
            word.start = from - start;
            word.end = to - start;
        }
        words.sort_by_key(|word| word.start);
    }
}

impl Timeline {
    pub(crate) fn edit_montage(&mut self, command: &EditCommand) -> Outcome {
        match command {
            EditCommand::SetPace {
                clip,
                speed,
                pace,
                ripple,
            } => self.set_pace(*clip, *speed, pace, *ripple),
            EditCommand::Freeze { clip, at, duration } => self.freeze(*clip, *at, *duration),
            EditCommand::ClearRange { start, end, ripple } => {
                self.clear_range(*start, *end, *ripple)
            }
            EditCommand::CloseGaps { track: None } => self.close_shared_gaps(),
            EditCommand::CloseGaps { track: Some(track) } => self.close_track_gaps(*track),
            EditCommand::SetSource {
                clip,
                asset,
                source_start,
            } => self.set_source(*clip, *asset, *source_start),
            EditCommand::Restore { timeline } => {
                *self = Self::clone(timeline);
                Ok(())
            }
            _ => self.edit_labels(command),
        }
    }

    fn edit_labels(&mut self, command: &EditCommand) -> Outcome {
        match command {
            EditCommand::SetGroup { clips, group } => {
                for id in clips {
                    self.clip_mut(*id)?.group = *group;
                }
            }
            EditCommand::SetClipName { clip, name } => {
                self.clip_mut(*clip)?.name.clone_from(name);
            }
            EditCommand::SetClipTint { clips, tint } => {
                for id in clips {
                    self.clip_mut(*id)?.tint = *tint;
                }
            }
            EditCommand::SetMarker { marker } => {
                if !(TimeCode::ZERO..=LONGEST_EDIT).contains(&marker.at) {
                    return Err(EditError::MarkerOutside);
                }
                *self
                    .markers
                    .iter_mut()
                    .find(|known| known.id == marker.id)
                    .ok_or(EditError::UnknownMarker(marker.id))? = marker.clone();
            }
            _ => return Err(EditError::NotApplicable),
        }
        Ok(())
    }

    pub(crate) fn grouped(&self, ids: &[ClipId]) -> Result<Vec<ClipId>, EditError> {
        let mut groups = HashSet::new();
        for id in ids {
            groups.extend(self.locate(*id)?.1.group);
        }
        let known: HashSet<_> = ids.iter().copied().collect();
        let partners = self.clips().filter(|(_, clip)| {
            !known.contains(&clip.id) && clip.group.is_some_and(|group| groups.contains(&group))
        });
        let partners: Vec<_> = partners.map(|(_, clip)| clip.id).collect();
        Ok(ids.iter().copied().chain(partners).collect())
    }

    fn set_source(&mut self, id: ClipId, asset: crate::ids::AssetId, from: TimeCode) -> Outcome {
        let clip = self.clip_mut(id)?;
        let speed = clip.speed().unwrap_or(Speed::NORMAL);
        if matches!(clip.content, Content::Caption { .. } | Content::Adjustment) {
            return Err(EditError::NotApplicable);
        }
        clip.content = Content::Asset {
            asset_id: asset,
            source_start: from,
            speed,
        };
        Ok(())
    }

    fn set_pace(&mut self, id: ClipId, speed: Speed, pace: &Pace, ripple: bool) -> Outcome {
        let ids = self.linked(&[id])?;
        let main = self.locate(id)?.1;
        for partner in &ids {
            let other = self.locate(*partner)?.1;
            let is_together = other.start == main.start
                && other.duration == main.duration
                && other.speed() == main.speed()
                && other.pace.direction == main.pace.direction
                && other.pace.ramp == main.pace.ramp;
            if !is_together {
                return Err(EditError::UnevenLink);
            }
        }
        self.repace(id, &ids, ripple, |clip| {
            clip.change_pace(speed, pace.clone())
        })
    }

    pub(crate) fn repace(
        &mut self,
        id: ClipId,
        ids: &[ClipId],
        ripple: bool,
        change: impl Fn(&mut Clip) -> Option<Remap>,
    ) -> Outcome {
        let (start, before) = {
            let (_, clip) = self.locate(id)?;
            (clip.start, clip.end())
        };
        let mut moved = None;
        for own in ids {
            let remap = change(self.clip_mut(*own)?).ok_or(EditError::NotApplicable)?;
            if *own == id {
                moved = Some(remap);
            }
        }
        let after = self.locate(id)?.1.end();
        if let Some(moved) = moved.filter(|_| self.speaks(ids)) {
            self.remap_captions(start, before, after, &moved);
        }
        if ripple {
            self.shift_from(before, after - before);
        }
        Ok(())
    }

    fn remap_captions(
        &mut self,
        start: TimeCode,
        before: TimeCode,
        after: TimeCode,
        moved: &Remap,
    ) {
        let scaled = |at: TimeCode| {
            if at <= start {
                at
            } else if at >= before {
                at + (after - before)
            } else {
                start + moved.time(at - start)
            }
        };
        for track in self.unlocked_tracks() {
            if track.kind != TrackKind::Caption {
                continue;
            }
            for clip in track.clips.iter_mut().filter(|clip| clip.start < before) {
                let origin = clip.start;
                if moved.mirrors() {
                    if origin >= start && clip.end() <= before {
                        mirror_words(clip, moved, start);
                    }
                    continue;
                }
                let end = scaled(clip.end());
                clip.start = scaled(origin);
                clip.duration = end - clip.start;
                if let Content::Caption { words, .. } = &mut clip.content {
                    for word in words {
                        word.start = scaled(origin + word.start) - clip.start;
                        word.end = scaled(origin + word.end) - clip.start;
                    }
                }
            }
        }
    }

    fn freeze(&mut self, id: ClipId, at: TimeCode, duration: TimeCode) -> Outcome {
        let frame = self.canvas.frame_rate.frame_duration();
        let (track, clip) = self.locate(id)?;
        let is_picture = self
            .track(track)
            .is_some_and(|track| track.kind == TrackKind::Video);
        if !is_picture || clip.pace.direction == Direction::Still || duration <= TimeCode::ZERO {
            return Err(EditError::NotApplicable);
        }
        if at < clip.start || at >= clip.end() {
            return Err(EditError::CutOutsideClip);
        }
        let mut still = clip
            .still_at(at - clip.start, frame)
            .ok_or(EditError::NotApplicable)?;
        let is_first = at == clip.start;
        self.unlocked_track(track)?;
        let ids = self.linked(&[id])?;
        let used = self.used();
        for own in &ids {
            let (_, clip) = self.locate(*own)?;
            if clip.start < at && at < clip.end() {
                self.split(*own, at, &used)?;
            }
        }
        if self.speaks(&ids) {
            self.split_captions(at)?;
        }
        if is_first {
            still.transition_in = self.clip_mut(id)?.transition_in.take();
        }
        self.shift_from(at, duration);
        still.id = self.used().split_clip(id, at);
        still.start = at;
        still.duration = duration;
        self.unlocked_track(track)?.clips.push(still);
        Ok(())
    }

    fn split_captions(&mut self, at: TimeCode) -> Outcome {
        let used = self.used();
        let captions = self
            .unlocked_tracks()
            .filter(|track| track.kind == TrackKind::Caption);
        for track in captions {
            let mut added = Vec::new();
            for clip in &mut track.clips {
                if clip.start < at && at < clip.end() {
                    added.push(split_clip(clip, at, &used)?);
                }
            }
            track.clips.extend(added);
            track.clips.retain(is_worth_keeping);
        }
        Ok(())
    }

    fn clear_range(&mut self, start: TimeCode, end: TimeCode, ripple: bool) -> Outcome {
        if end <= start || start.is_negative() {
            return Err(EditError::EmptyRange);
        }
        let used = self.used();
        let mut divided = Vec::new();
        for track in self.unlocked_tracks() {
            divided.extend(carve(track, start, end, &used)?);
        }
        self.unlink_uneven(&divided);
        if ripple {
            self.shift_from(end, start - end);
        }
        Ok(())
    }

    fn close_shared_gaps(&mut self) -> Outcome {
        let media = self
            .unlocked_tracks()
            .filter(|track| track.kind != TrackKind::Caption);
        let found = gaps(media.flat_map(|track| spans(track)));
        if found.is_empty() {
            return Err(EditError::NoGap);
        }
        for (start, end) in found.into_iter().rev() {
            self.collapse(start, end)?;
        }
        Ok(())
    }

    fn close_track_gaps(&mut self, id: TrackId) -> Outcome {
        let found = gaps(spans(self.unlocked_track(id)?));
        let mut closed = false;
        for (start, end) in found.into_iter().rev() {
            let mut draft = self.clone();
            draft.collapse(start, end)?;
            draft.normalize();
            if validate_tracks(&draft.tracks).is_ok() {
                *self = draft;
                closed = true;
            }
        }
        if closed {
            Ok(())
        } else {
            Err(EditError::NoGap)
        }
    }
}

#[cfg(test)]
mod tests;
