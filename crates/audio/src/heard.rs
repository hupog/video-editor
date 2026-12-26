use crate::{gain, level, position};
use domain::{Clip, Content, Direction, TimeCode, Timeline, Track, TrackKind};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Heard<'a> {
    pub clip: &'a Clip,
    pub clean_voice: bool,
    pub from: Option<TimeCode>,
    pub to: Option<TimeCode>,
    offset: TimeCode,
    level: f32,
    holders: Vec<(&'a Clip, TimeCode)>,
}

#[cfg(test)]
impl<'a> Heard<'a> {
    pub(crate) fn alone(clip: &'a Clip) -> Self {
        Around::everything().hold(clip, 1.0)
    }
}

impl Heard<'_> {
    pub fn start(&self) -> TimeCode {
        self.clip.start + self.offset
    }

    pub fn gain(&self, elapsed: TimeCode) -> f32 {
        let at = self.start() + elapsed;
        let holders = self.holders.iter();
        holders.fold(
            gain(self.clip, elapsed) * self.level,
            |level, (holder, start)| level * gain(holder, at - *start),
        )
    }

    pub(crate) fn frame(&self, frame: usize) -> usize {
        let frame = i64::try_from(frame).unwrap_or(i64::MAX);
        usize::try_from(position(self.start()).saturating_add(frame)).unwrap_or(0)
    }

    pub fn frames_in(&self, window: &Range<usize>, length: usize) -> Option<Range<usize>> {
        let whole = |frame: usize| i64::try_from(frame).unwrap_or(i64::MAX);
        let start = position(self.start());
        let first = self.from.map_or(0, position).max(whole(window.start));
        let last = self.to.map_or(i64::MAX, position).min(whole(window.end));
        let inside = |at: i64| usize::try_from(at - start).unwrap_or(0).min(length);
        let frames = inside(first)..inside(last);
        (!frames.is_empty()).then_some(frames)
    }
}

struct Around<'a> {
    clean_voice: bool,
    from: Option<TimeCode>,
    to: Option<TimeCode>,
    offset: TimeCode,
    level: f32,
    holders: Vec<(&'a Clip, TimeCode)>,
}

impl<'a> Around<'a> {
    const fn everything() -> Self {
        Self {
            clean_voice: false,
            from: None,
            to: None,
            offset: TimeCode::ZERO,
            level: 1.0,
            holders: Vec::new(),
        }
    }

    fn hold(&self, clip: &'a Clip, level: f32) -> Heard<'a> {
        Heard {
            clip,
            clean_voice: self.clean_voice || clip.sound.clean_voice,
            from: self.from,
            to: self.to,
            offset: self.offset,
            level: level * self.level,
            holders: self.holders.clone(),
        }
    }

    fn inside(&self, clip: &'a Clip, source_start: TimeCode, level: f32) -> Self {
        let start = clip.start + self.offset;
        let end = start + clip.duration;
        let mut holders = self.holders.clone();
        holders.push((clip, start));
        Self {
            clean_voice: self.clean_voice || clip.sound.clean_voice,
            from: Some(self.from.map_or(start, |from| from.max(start))),
            to: Some(self.to.map_or(end, |to| to.min(end))),
            offset: start - source_start,
            level: level * self.level,
            holders,
        }
    }

    fn gather(&self, timeline: &'a Timeline, tracks: &'a [Track], found: &mut Vec<Heard<'a>>) {
        let solo = tracks.iter().any(|track| track.state.solo);
        let audible = tracks.iter().filter(|track| {
            track.kind == TrackKind::Audio && !track.state.muted && (!solo || track.state.solo)
        });
        for track in audible {
            let level = level(track.state.gain_db);
            for clip in track.clips.iter().filter(|clip| !clip.disabled) {
                match clip.content {
                    _ if clip.pace.direction == Direction::Still => {}
                    Content::Nested {
                        sequence,
                        source_start,
                        ..
                    } if clip.is_plain() && clip.sound.duck_db <= 0.0 => {
                        if let Some(sequence) = timeline.sequence(sequence) {
                            let inner = self.inside(clip, source_start, level);
                            inner.gather(timeline, sequence.tracks(), found);
                        }
                    }
                    _ => found.push(self.hold(clip, level)),
                }
            }
        }
    }
}

pub fn heard_clips<'a>(timeline: &'a Timeline, tracks: &'a [Track]) -> Vec<Heard<'a>> {
    let mut found = Vec::new();
    Around::everything().gather(timeline, tracks, &mut found);
    found
}
