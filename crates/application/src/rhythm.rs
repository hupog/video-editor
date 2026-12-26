use crate::manual::Transcripts;
use domain::{
    AssetCatalog, AssetId, Clip, ClipId, Content, Edge, EditCommand, LinkId, TimeCode, TimeRange,
    Timeline, Track, TrackKind, TrimMode,
};
use std::collections::{HashMap, HashSet};

const REACH: TimeCode = TimeCode::from_millis(300);
const SHORTEST: TimeCode = TimeCode::from_millis(200);

pub(crate) type Beats = HashMap<AssetId, Vec<TimeCode>>;

pub(crate) struct Chosen {
    clips: HashSet<ClipId>,
    links: HashSet<LinkId>,
}

impl Chosen {
    pub(crate) fn new(timeline: &Timeline, clips: &[ClipId]) -> Self {
        let clips: HashSet<_> = clips.iter().copied().collect();
        let own = timeline
            .clips()
            .filter(|(_, clip)| clips.contains(&clip.id));
        let links = own.filter_map(|(_, clip)| clip.link).collect();
        Self { clips, links }
    }

    pub(crate) fn has(&self, clip: &Clip) -> bool {
        self.clips.is_empty()
            || self.clips.contains(&clip.id)
            || clip.link.is_some_and(|link| self.links.contains(&link))
    }
}

pub(crate) fn beats_heard(timeline: &Timeline, beats: &Beats) -> Vec<TimeCode> {
    let rate = timeline.canvas().frame_rate;
    let mut heard: Vec<_> = domain::music(timeline)
        .filter_map(|(clip, asset)| Some(domain::beats_in(clip, beats.get(&asset)?)))
        .flatten()
        .map(|beat| rate.snap(beat))
        .collect();
    heard.sort_unstable();
    heard.dedup();
    heard
}

fn source_at(clip: &Clip, at: TimeCode) -> Option<(AssetId, TimeCode)> {
    let Content::Asset {
        asset_id,
        source_start,
        speed,
    } = &clip.content
    else {
        return None;
    };
    let elapsed = speed.timeline_to_source(at - clip.start);
    Some((*asset_id, *source_start + elapsed))
}

fn is_spoken(clip: &Clip, (from, to): (TimeCode, TimeCode), transcripts: &Transcripts) -> bool {
    let (Some((asset, start)), Some((_, end))) = (source_at(clip, from), source_at(clip, to))
    else {
        return false;
    };
    let (Some(transcript), Ok(range)) = (transcripts.get(&asset), TimeRange::new(start, end))
    else {
        return false;
    };
    let mut words = transcript.words_within(range);
    words.any(|word| word.text.contains(char::is_alphanumeric))
}

fn cuts_speech(
    timeline: &Timeline,
    links: [Option<LinkId>; 2],
    (from, to): (TimeCode, TimeCode),
    transcripts: &Transcripts,
) -> bool {
    let span = (from.min(to), from.max(to));
    domain::audible(timeline)
        .filter(|clip| clip.link.is_some() && links.contains(&clip.link))
        .filter(|clip| clip.start == from || clip.end() == from)
        .any(|clip| is_spoken(clip, span, transcripts))
}

fn cuts(track: &Track, chosen: &Chosen) -> Vec<(ClipId, ClipId)> {
    track
        .clips
        .windows(2)
        .filter(|pair| pair[0].end() == pair[1].start)
        .filter(|pair| pair.iter().any(|clip| chosen.has(clip)))
        .map(|pair| (pair[0].id, pair[1].id))
        .collect()
}

fn moved(
    draft: &Timeline,
    (left, right): (ClipId, ClipId),
    beat: TimeCode,
    transcripts: &Transcripts,
    catalog: &AssetCatalog,
) -> Option<(EditCommand, Timeline)> {
    let ((_, before), (_, after)) = (draft.clip(left)?, draft.clip(right)?);
    let from = after.start;
    let has_room = beat - before.start >= SHORTEST && after.end() - beat >= SHORTEST;
    if !has_room || cuts_speech(draft, [before.link, after.link], (from, beat), transcripts) {
        return None;
    }
    let command = EditCommand::Trim {
        clip: right,
        edge: Edge::Start,
        delta: beat - from,
        mode: TrimMode::Roll,
    };
    let next = domain::apply(draft, std::slice::from_ref(&command), catalog).ok()?;
    Some((command, next))
}

pub(crate) fn on_beat(
    timeline: &Timeline,
    chosen: &Chosen,
    beats: &Beats,
    transcripts: &Transcripts,
    catalog: &AssetCatalog,
) -> Result<Vec<EditCommand>, &'static str> {
    let beats = beats_heard(timeline, beats);
    if beats.is_empty() {
        return Err("no music with a clear beat is heard");
    }
    let pictures = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Video && !track.state.locked);
    let mut draft = timeline.clone();
    let mut commands = Vec::new();
    let mut is_ready = false;
    for cut in pictures.flat_map(|track| cuts(track, chosen)) {
        let Some(from) = draft.clip(cut.1).map(|(_, clip)| clip.start) else {
            continue;
        };
        let distance = |beat: &TimeCode| (*beat - from).max(from - *beat);
        let first = beats.partition_point(|beat| *beat < from - REACH);
        let mut near: Vec<_> = beats[first..]
            .iter()
            .copied()
            .take_while(|beat| *beat <= from + REACH)
            .collect();
        near.sort_by_key(distance);
        if near.first() == Some(&from) {
            is_ready = true;
            continue;
        }
        let found = near
            .into_iter()
            .find_map(|beat| moved(&draft, cut, beat, transcripts, catalog));
        if let Some((command, next)) = found {
            commands.push(command);
            draft = next;
        }
    }
    if commands.is_empty() {
        return Err(if is_ready {
            "the cuts are already on the beat"
        } else {
            "no cut can move to a beat"
        });
    }
    Ok(commands)
}

fn picture_end(timeline: &Timeline) -> TimeCode {
    let pictures = timeline.tracks().iter();
    pictures
        .filter(|track| track.kind == TrackKind::Video)
        .map(Track::end)
        .max()
        .unwrap_or_default()
}

pub(crate) fn music_ended_with(
    before: &Timeline,
    after: &Timeline,
    is_music: impl Fn(AssetId) -> bool,
) -> Vec<EditCommand> {
    let (old, new) = (picture_end(before), picture_end(after));
    let frame = before.canvas().frame_rate.frame_duration();
    if new >= old {
        return Vec::new();
    }
    domain::music(before)
        .filter(|(_, asset)| is_music(*asset))
        .filter(|(clip, _)| (clip.end() - old).max(old - clip.end()) <= frame)
        .filter_map(|(clip, _)| after.clip(clip.id))
        .filter(|(track, clip)| !track.state.locked && clip.start < new && clip.end() > new)
        .map(|(_, clip)| EditCommand::Trim {
            clip: clip.id,
            edge: Edge::End,
            delta: new - clip.end(),
            mode: TrimMode::Normal,
        })
        .collect()
}

#[cfg(test)]
mod tests;
