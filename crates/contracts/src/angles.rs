use crate::model::{ClipDto, TimelineDto, TrackDto, TrackType};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngleDto<'a> {
    pub track: Uuid,
    pub clip: Option<&'a ClipDto>,
    pub shown: bool,
}

impl TimelineDto {
    pub fn angles_at(&self, at_ticks: i64) -> Vec<AngleDto<'_>> {
        let pictures = || {
            let tracks = self.tracks.iter();
            tracks.filter(|track| track.kind == TrackType::Video)
        };
        let mut shared: HashMap<Uuid, usize> = HashMap::new();
        for link in pictures()
            .flat_map(|track| &track.clips)
            .filter_map(|clip| clip.link_id)
        {
            *shared.entry(link).or_default() += 1;
        }
        shared.retain(|_, count| *count > 1);
        let is_angle =
            |clip: &&ClipDto| clip.link_id.is_some_and(|link| shared.contains_key(&link));
        let under = |track: &'_ TrackDto| -> Option<Uuid> {
            let mut clips = track.clips.iter().filter(is_angle);
            clips
                .find(|clip| clip.contains(at_ticks))
                .and_then(|clip| clip.link_id)
        };
        let Some(link) = pictures().find_map(under) else {
            return Vec::new();
        };
        let mut angles: Vec<_> = pictures()
            .filter(|track| track.clips.iter().any(|clip| is_angle(&clip)))
            .map(|track| AngleDto {
                track: track.id,
                clip: track
                    .clips
                    .iter()
                    .find(|clip| clip.link_id == Some(link) && clip.contains(at_ticks)),
                shown: false,
            })
            .collect();
        let shown = angles
            .iter()
            .rposition(|angle| angle.clip.is_some_and(|clip| !clip.disabled));
        if let Some(index) = shown {
            angles[index].shown = true;
        }
        angles
    }
}
