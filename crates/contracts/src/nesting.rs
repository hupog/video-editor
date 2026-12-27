mod lost;

use crate::model::{ClipKind, MarkerDto, TimelineCommandDto, TimelineDto, TrackDto};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedDto {
    pub id: Uuid,
    pub duration_ticks: i64,
    pub tracks: Vec<TrackDto>,
    pub markers: Vec<MarkerDto>,
}

impl TimelineDto {
    #[must_use]
    pub fn opened(&self, sequence: Uuid) -> Option<Self> {
        let nested = self.nested.iter().find(|nested| nested.id == sequence)?;
        Some(Self {
            duration_ticks: nested.duration_ticks,
            tracks: nested.tracks.clone(),
            markers: nested.markers.clone(),
            ..self.clone()
        })
    }

    pub fn is_reachable(&self, sequence: Uuid) -> bool {
        let mut pending = vec![&self.tracks];
        let mut seen = Vec::new();
        while let Some(tracks) = pending.pop() {
            for clip in tracks.iter().flat_map(|track| &track.clips) {
                let ClipKind::Nested { sequence: id, .. } = clip.kind else {
                    continue;
                };
                if id == sequence {
                    return true;
                }
                if !seen.contains(&id) {
                    seen.push(id);
                    let inner = self.nested.iter().find(|nested| nested.id == id);
                    pending.extend(inner.map(|nested| &nested.tracks));
                }
            }
        }
        false
    }

    pub fn nested_number(&self, sequence: Uuid) -> usize {
        let position = self.nested.iter().position(|nested| nested.id == sequence);
        position.map_or(0, |position| position + 1)
    }
}

impl TimelineCommandDto {
    #[must_use]
    pub fn inside(sequence: Option<Uuid>, commands: Vec<Self>) -> Vec<Self> {
        match sequence {
            Some(sequence) => vec![Self::InNested { sequence, commands }],
            None => commands,
        }
    }
}
