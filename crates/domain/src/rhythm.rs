use crate::fingerprint::{Analyses, audible};
use crate::ids::AssetId;
use crate::time::TimeCode;
use crate::timeline::{Clip, Content, Timeline};
use std::collections::HashMap;

const FEWEST_BEATS: usize = 4;
const USUAL_TEMPOS: std::ops::RangeInclusive<f64> = 20.0..=400.0;

pub fn tempo(beats: &[TimeCode]) -> Option<f64> {
    let (first, last) = (beats.first()?, beats.last()?);
    if beats.len() < FEWEST_BEATS || last <= first {
        return None;
    }
    let gaps = u32::try_from(beats.len() - 1).ok()?;
    let found = f64::from(gaps) * 60.0 / (*last - *first).as_seconds();
    USUAL_TEMPOS.contains(&found).then_some(found)
}

pub fn music(timeline: &Timeline) -> impl Iterator<Item = (&Clip, AssetId)> {
    audible(timeline).filter_map(|clip| match &clip.content {
        Content::Asset { asset_id, .. } if clip.link.is_none() => Some((clip, *asset_id)),
        _ => None,
    })
}

pub fn beats_in(clip: &Clip, beats: &[TimeCode]) -> Vec<TimeCode> {
    let (Content::Asset { .. }, Some(range)) = (&clip.content, clip.source_range()) else {
        return Vec::new();
    };
    let mut heard: Vec<_> = beats
        .iter()
        .filter(|beat| range.contains(**beat))
        .filter_map(|beat| Some(clip.start + clip.elapsed_at(*beat)?))
        .collect();
    heard.sort_unstable();
    heard
}

pub(crate) fn music_tempo(timeline: &Timeline, analyses: &Analyses) -> Option<f64> {
    let mut heard: HashMap<AssetId, (TimeCode, f64)> = HashMap::new();
    for (clip, asset) in music(timeline) {
        let beats = analyses.get(&asset).and_then(|own| own.beats.as_deref());
        let shown = beats_in(clip, beats.unwrap_or_default());
        if let Some(tempo) = tempo(&shown) {
            let (length, _) = heard.entry(asset).or_insert((TimeCode::ZERO, tempo));
            *length += clip.duration;
        }
    }
    let longest = heard
        .into_iter()
        .max_by_key(|(asset, (length, _))| (*length, *asset));
    longest.map(|(_, (_, tempo))| tempo)
}

#[cfg(test)]
mod tests;
