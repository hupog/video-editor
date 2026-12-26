use audio::{SoundRack, Tape, level};
use domain::{SoundEffects, Track};
use std::collections::HashSet;
use std::ops::Range;

pub(super) struct Strip {
    pub(super) track: usize,
    pub(super) sum: Tape,
    effects: Option<(SoundRack, f32)>,
}

pub(super) fn settling(tracks: &[Track]) -> usize {
    let own = tracks.iter().map(|track| &track.state.effects);
    own.map(SoundRack::settling).max().unwrap_or_default()
}

pub(super) fn whole_settling(tracks: &[Track]) -> usize {
    let clips = tracks.iter().flat_map(|track| &track.clips);
    let own = clips.map(|clip| SoundRack::settling(&clip.sound.effects));
    settling(tracks) + own.max().unwrap_or_default()
}

impl Strip {
    pub(super) fn of(
        tracks: &[Track],
        heard: &HashSet<usize>,
        metered: bool,
        first: usize,
    ) -> Vec<Self> {
        let tracks = tracks.iter().enumerate();
        tracks
            .filter(|(index, _)| heard.contains(index))
            .filter_map(|(index, track)| {
                let rack = SoundRack::of(&track.state.effects);
                (metered || rack.is_some()).then(|| Self {
                    track: index,
                    sum: Tape::starting(first),
                    effects: rack.map(|rack| (rack, level(track.state.gain_db))),
                })
            })
            .collect()
    }

    pub(super) const fn has_effects(&self) -> bool {
        self.effects.is_some()
    }

    pub(super) fn gain(&self) -> f32 {
        self.effects.as_ref().map_or(1.0, |(_, gain)| *gain)
    }

    pub(super) fn take(&mut self, range: Range<usize>, lowered: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let end = range.end;
        let mut samples = self.sum.get(range).to_vec();
        self.sum.forget(end);
        add(&mut samples, lowered, 1.0);
        if let Some((rack, gain)) = &mut self.effects {
            rack.process(&mut samples);
            for value in samples.iter_mut().flatten() {
                *value *= *gain;
            }
        }
        samples
    }
}

pub(super) fn add(output: &mut [[f32; 2]], samples: &[[f32; 2]], gain: f32) {
    let pairs = output.as_flattened_mut().iter_mut();
    for (to, from) in pairs.zip(samples.as_flattened()) {
        *to += from * gain;
    }
}

pub(super) struct Insert {
    rack: SoundRack,
    settling: usize,
    pub(super) tail: usize,
    next: Option<usize>,
    effects: SoundEffects,
}

impl Insert {
    pub(super) fn of(effects: &SoundEffects) -> Option<Self> {
        SoundRack::of(effects).map(|rack| Self {
            rack,
            settling: SoundRack::settling(effects),
            tail: SoundRack::tail(effects),
            next: None,
            effects: *effects,
        })
    }

    pub(super) fn start(&mut self, at: usize) -> usize {
        if self.next == Some(at) {
            return at;
        }
        if self.next.is_some()
            && let Some(rack) = SoundRack::of(&self.effects)
        {
            self.rack = rack;
        }
        at.saturating_sub(self.settling)
    }

    pub(super) fn process(&mut self, frames: &Range<usize>, samples: &mut [[f32; 2]]) {
        self.rack.process(samples);
        self.next = Some(frames.end);
    }
}
