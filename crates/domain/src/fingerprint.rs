use crate::ids::{AssetId, StyleId};
use crate::media::{Analysis, Transcript};
use crate::rhythm::music_tempo;
use crate::time::TimeCode;
use crate::timeline::{Clip, Content, Timeline, Track, TrackKind, TransitionKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptionUse {
    pub style: Option<StyleId>,
    pub per_minute: f64,
    pub words_each: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub duration: TimeCode,
    pub shots: usize,
    pub opening: TimeCode,
    pub cuts_by_third: [usize; 3],
    pub captions: Option<CaptionUse>,
    pub titles: Option<usize>,
    pub transitions: Option<Vec<(TransitionKind, usize)>>,
    pub words_per_minute: Option<f64>,
    #[serde(default)]
    pub tempo: Option<f64>,
}

const UNSEEN: TimeCode = TimeCode::from_millis(200);
const SAME_PLACE: TimeCode = TimeCode::from_millis(2);
const SAME_LOOK: f32 = 0.001;

pub type Analyses = HashMap<AssetId, Analysis>;

impl Fingerprint {
    pub fn of_timeline(timeline: &Timeline, analyses: &Analyses) -> Self {
        let duration = timeline.duration();
        let captions: Vec<_> = shown(timeline, TrackKind::Caption)
            .filter_map(|clip| match &clip.content {
                Content::Caption { words, style } => Some((words.len(), style)),
                _ => None,
            })
            .collect();
        let pictures = || shown(timeline, TrackKind::Video);
        let titles = pictures().filter(|clip| matches!(clip.content, Content::Title { .. }));
        let words = heard(timeline, analyses).map(Iterator::count);
        let is_known = audible(timeline).all(|clip| match &clip.content {
            Content::Asset { asset_id, .. } => analyses.contains_key(asset_id),
            _ => false,
        });
        Self {
            captions: Some(CaptionUse {
                style: most_frequent(captions.iter().map(|(_, style)| (*style).clone()))
                    .first()
                    .map(|(style, _)| style.clone()),
                per_minute: per_minute(captions.len(), duration),
                words_each: ratio(
                    captions.iter().map(|(words, _)| words).sum(),
                    captions.len(),
                ),
            }),
            titles: Some(titles.count()),
            transitions: Some(most_frequent(
                pictures().filter_map(|clip| Some(clip.transition_in?.kind)),
            )),
            tempo: music_tempo(timeline, analyses),
            words_per_minute: is_known.then(|| per_minute(words.sum(), duration)),
            ..Self::of_picture(duration, &cuts(timeline, analyses))
        }
    }

    pub fn of_video(duration: TimeCode, cuts: &[TimeCode], speech: Option<&Transcript>) -> Self {
        let words = speech.map(|speech| {
            let segments = speech.segments.iter();
            segments.map(|segment| segment.words.len()).sum()
        });
        Self {
            words_per_minute: words.map(|words| per_minute(words, duration)),
            ..Self::of_picture(duration, cuts)
        }
    }

    fn of_picture(duration: TimeCode, cuts: &[TimeCode]) -> Self {
        let mut cuts_by_third = [0; 3];
        for cut in cuts {
            let third = cut.ticks() * 3 / duration.ticks().max(1);
            cuts_by_third[usize::try_from(third).unwrap_or(0).min(2)] += 1;
        }
        Self {
            duration,
            shots: cuts.len() + 1,
            opening: cuts.first().copied().unwrap_or(duration),
            cuts_by_third,
            captions: None,
            titles: None,
            transitions: None,
            words_per_minute: None,
            tempo: None,
        }
    }

    pub fn average_shot(&self) -> TimeCode {
        let shots = i64::try_from(self.shots).unwrap_or(i64::MAX);
        TimeCode::from_ticks(self.duration.ticks() / shots.max(1))
    }

    pub fn cuts_per_minute(&self) -> f64 {
        per_minute(self.shots.saturating_sub(1), self.duration)
    }
}

fn amount(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

fn ratio(total: usize, parts: usize) -> f64 {
    amount(total) / amount(parts.max(1))
}

fn per_minute(count: usize, duration: TimeCode) -> f64 {
    if duration <= TimeCode::ZERO {
        return 0.0;
    }
    amount(count) * 60.0 / duration.as_seconds()
}

fn most_frequent<T: PartialEq>(found: impl Iterator<Item = T>) -> Vec<(T, usize)> {
    let mut counted: Vec<(T, usize)> = Vec::new();
    for item in found {
        match counted.iter_mut().find(|(known, _)| *known == item) {
            Some((_, times)) => *times += 1,
            None => counted.push((item, 1)),
        }
    }
    counted.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
    counted
}

fn visible(timeline: &Timeline, kind: TrackKind) -> impl DoubleEndedIterator<Item = &Track> {
    timeline
        .tracks()
        .iter()
        .filter(move |track| track.kind == kind && !track.state.hidden)
}

fn shown(timeline: &Timeline, kind: TrackKind) -> impl Iterator<Item = &Clip> {
    visible(timeline, kind)
        .flat_map(|track| &track.clips)
        .filter(|clip| !clip.disabled)
}

pub fn audible(timeline: &Timeline) -> impl Iterator<Item = &Clip> {
    let solo = timeline.tracks().iter().any(|track| track.state.solo);
    timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Audio && !track.state.muted)
        .filter(move |track| !solo || track.state.solo)
        .flat_map(|track| &track.clips)
        .filter(|clip| !clip.disabled)
}

fn is_picture(clip: &Clip) -> bool {
    !clip.disabled
        && !matches!(
            clip.content,
            Content::Title { .. } | Content::Adjustment | Content::Shape { .. }
        )
}

fn fills_the_frame(clip: &Clip) -> bool {
    clip.mask.is_none() && clip.transform.scale.sample(TimeCode::ZERO) >= 1.0
}

fn picture_at(timeline: &Timeline, at: TimeCode) -> Option<&Clip> {
    let layers = || {
        visible(timeline, TrackKind::Video)
            .rev()
            .filter_map(move |track| track.clip_at(at))
            .filter(|clip| is_picture(clip))
    };
    layers()
        .find(|clip| fills_the_frame(clip))
        .or_else(|| layers().next())
}

fn goes_on(before: Option<&Clip>, after: Option<&Clip>) -> bool {
    let (Some(before), Some(after)) = (before, after) else {
        return before.is_none() && after.is_none();
    };
    if before.id == after.id {
        return true;
    }
    let (
        Content::Asset {
            asset_id, speed, ..
        },
        Content::Asset {
            asset_id: next,
            speed: next_speed,
            source_start,
        },
    ) = (&before.content, &after.content)
    else {
        return false;
    };
    let gap = before
        .source_range()
        .map_or(TimeCode::ZERO, |range| *source_start - range.end());
    asset_id == next
        && speed == next_speed
        && before.pace.is_steady()
        && after.pace.is_steady()
        && before.end() == after.start
        && gap.max(-gap) <= SAME_PLACE
        && has_same_look(before, after)
}

fn has_same_look(before: &Clip, after: &Clip) -> bool {
    let look = |clip: &Clip, at| {
        let shape = &clip.transform;
        [&shape.x, &shape.y, &shape.scale, &shape.rotation].map(|value| value.sample(at))
    };
    look(before, before.duration)
        .iter()
        .zip(look(after, TimeCode::ZERO))
        .all(|(old, new)| (old - new).abs() < SAME_LOOK)
}

fn cuts(timeline: &Timeline, analyses: &Analyses) -> Vec<TimeCode> {
    let end = timeline.duration();
    let mut times: Vec<_> = shown(timeline, TrackKind::Video)
        .filter(|clip| is_picture(clip))
        .flat_map(|clip| [clip.start, clip.end()])
        .chain([TimeCode::ZERO, end])
        .collect();
    times.sort_unstable();
    times.dedup();
    let mut cuts = Vec::new();
    let mut previous = None;
    for span in times.windows(2) {
        let picture = picture_at(timeline, span[0]);
        if span[0] > TimeCode::ZERO && !goes_on(previous, picture) {
            cuts.push(span[0]);
        }
        if let Some(clip) = picture {
            cuts.extend(recorded_cuts(clip, analyses).filter(|cut| {
                *cut > clip.start + UNSEEN
                    && *cut < clip.end() - UNSEEN
                    && (span[0]..span[1]).contains(cut)
            }));
        }
        previous = picture;
    }
    cuts
}

fn recorded_cuts<'a>(
    clip: &'a Clip,
    analyses: &'a Analyses,
) -> impl Iterator<Item = TimeCode> + use<'a> {
    let recording = match &clip.content {
        Content::Asset { asset_id, .. } => analyses.get(asset_id),
        _ => None,
    };
    recording.into_iter().flat_map(move |analysis| {
        analysis
            .scene_cuts
            .iter()
            .filter(move |cut| {
                clip.source_range()
                    .is_some_and(|range| **cut >= range.start())
            })
            .filter_map(move |cut| Some(clip.start + clip.elapsed_at(*cut)?))
    })
}

fn heard<'a>(
    timeline: &'a Timeline,
    analyses: &'a Analyses,
) -> impl Iterator<Item = impl Iterator<Item = &'a str>> {
    let mut clips: Vec<_> = audible(timeline).collect();
    clips.sort_by_key(|clip| clip.start);
    clips.into_iter().filter_map(|clip| {
        let Content::Asset { asset_id, .. } = &clip.content else {
            return None;
        };
        let (known, range) = (analyses.get(asset_id)?, clip.source_range()?);
        let words = known.transcript.words_within(range);
        Some(
            words
                .filter(move |word| range.contains(word.range.start()))
                .map(|word| word.text.trim()),
        )
    })
}

pub fn spoken(timeline: &Timeline, analyses: &Analyses) -> String {
    let words: Vec<_> = heard(timeline, analyses).flatten().collect();
    words.join(" ")
}

#[cfg(test)]
mod tests;
