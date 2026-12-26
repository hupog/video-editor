mod recording;

use audio::{Ducking, Heard, Resampling, SOUND_BLOCK, Tape, frames, heard_clips, limit, mix_clip};
use domain::{
    Asset, AssetId, CancelFlag, Content, MediaError, Sequence, TimeCode, TimeRange, Timeline, Track,
};
use recording::Recording;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unreadable {
    Fail,
    Silence,
}

#[derive(Clone, Copy)]
pub(crate) struct Scene<'a> {
    pub(crate) timeline: &'a Timeline,
    pub(crate) assets: &'a HashMap<AssetId, Asset>,
    pub(crate) unreadable: Unreadable,
    pub(crate) cancel: &'a CancelFlag,
}

pub(crate) struct Mixer<'a> {
    layers: Layers<'a>,
}

impl<'a> Mixer<'a> {
    pub(crate) fn starting(scene: Scene<'a>, block: usize) -> Self {
        let timeline = scene.timeline;
        let at = block * SOUND_BLOCK;
        Self {
            layers: Layers::starting(scene, timeline.tracks(), timeline.duration(), false, at),
        }
    }

    pub(crate) fn next_block(&mut self) -> Result<Option<Vec<[f32; 2]>>, MediaError> {
        let mut block = self.layers.next_block()?;
        if let Some(block) = &mut block {
            limit(block);
        }
        Ok(block)
    }
}

pub(crate) fn check_recordings(scene: Scene<'_>) -> Result<(), MediaError> {
    let (mut opened, mut visited) = (HashSet::new(), HashSet::new());
    let mut pending = vec![scene.timeline.tracks()];
    while let Some(tracks) = pending.pop() {
        for heard in heard_clips(scene.timeline, tracks) {
            match heard.clip.content {
                Content::Asset { asset_id, .. } if opened.insert(asset_id) => {
                    if let Some(asset) = scene.assets.get(&asset_id) {
                        recording::check(asset)?;
                    }
                }
                Content::Nested { sequence, .. } if visited.insert(sequence) => {
                    pending.extend(scene.timeline.sequence(sequence).map(Sequence::tracks));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

struct Layers<'a> {
    voices: Vec<Voice<'a>>,
    lowered: Vec<Voice<'a>>,
    ducking: Option<Ducking>,
    ahead: Tape,
    at: usize,
    length: usize,
}

impl<'a> Layers<'a> {
    fn starting(
        scene: Scene<'a>,
        tracks: &'a [Track],
        length: TimeCode,
        clean: bool,
        at: usize,
    ) -> Self {
        let (lowered, voices): (Vec<_>, Vec<_>) = heard_clips(scene.timeline, tracks)
            .into_iter()
            .filter_map(|heard| Voice::of(scene, heard, clean))
            .partition(|voice| voice.heard.clip.sound.duck_db > 0.0);
        let first = if lowered.is_empty() {
            at
        } else {
            at.saturating_sub(Ducking::BEHIND)
        };
        Self {
            ducking: (!lowered.is_empty()).then(|| Ducking::starting(first)),
            voices,
            lowered,
            ahead: Tape::starting(first),
            at,
            length: frames(length),
        }
    }

    fn next_block(&mut self) -> Result<Option<Vec<[f32; 2]>>, MediaError> {
        if self.at >= self.length {
            return Ok(None);
        }
        let end = (self.at + SOUND_BLOCK).min(self.length);
        let heard = self.ducking.as_ref().map_or(0, |_| Ducking::AHEAD);
        self.listen((end + heard).min(self.length))?;
        let mut output = self.ahead.get(self.at..end).to_vec();
        for voice in &mut self.lowered {
            voice.add(self.ducking.as_ref(), self.at, &mut output)?;
        }
        self.ahead.forget(end);
        if let Some(ducking) = &mut self.ducking {
            ducking.forget(end.saturating_sub(SOUND_BLOCK));
        }
        self.at = end;
        Ok(Some(output))
    }

    fn listen(&mut self, until: usize) -> Result<(), MediaError> {
        while self.ahead.end() < until {
            let start = self.ahead.end();
            let end = (start + SOUND_BLOCK).min(until);
            let mut mixed = vec![[0.0; 2]; end - start];
            for voice in &mut self.voices {
                voice.add(None, start, &mut mixed)?;
            }
            if let Some(ducking) = &mut self.ducking {
                ducking.hear(&mixed);
            }
            self.ahead.write(signed(start), &mixed);
        }
        Ok(())
    }
}

fn signed(frame: usize) -> i64 {
    i64::try_from(frame).unwrap_or(i64::MAX)
}

struct Voice<'a> {
    heard: Heard<'a>,
    resampling: Resampling,
    source: Source<'a>,
}

enum Source<'a> {
    Recording(Box<Recording<'a>>),
    Nested(Box<Nested<'a>>),
}

impl<'a> Voice<'a> {
    fn of(scene: Scene<'a>, heard: Heard<'a>, clean: bool) -> Option<Self> {
        let range = heard.clip.source_range()?;
        let clean = clean || heard.clean_voice;
        let (source, length) = match heard.clip.content {
            Content::Asset { asset_id, .. } => {
                let asset = scene.assets.get(&asset_id)?;
                let recording = Recording::new(scene, asset, range, clean);
                let length = recording.length();
                (Source::Recording(Box::new(recording)), length)
            }
            Content::Nested { sequence, .. } => {
                let sequence = scene.timeline.sequence(sequence)?;
                let nested = Nested::new(scene, sequence, range, clean);
                let length = nested.length;
                (Source::Nested(Box::new(nested)), length)
            }
            Content::Title { .. }
            | Content::Adjustment
            | Content::Caption { .. }
            | Content::Shape { .. } => return None,
        };
        Some(Self {
            resampling: Resampling::new(length, frames(heard.clip.duration)),
            heard,
            source,
        })
    }

    fn add(
        &mut self,
        ducking: Option<&Ducking>,
        at: usize,
        output: &mut [[f32; 2]],
    ) -> Result<(), MediaError> {
        let window = at..at + output.len();
        let length = self.resampling.length();
        let Some(all) = self.heard.frames_in(&window, length) else {
            self.source.close();
            return Ok(());
        };
        let step = self.resampling.within(SOUND_BLOCK);
        for start in all.clone().step_by(step) {
            let frames = start..(start + step).min(all.end);
            let samples = self.samples(frames.clone())?;
            mix_clip(&self.heard, frames, &samples, ducking, at, output);
        }
        Ok(())
    }

    fn samples(&mut self, frames: Range<usize>) -> Result<Vec<[f32; 2]>, MediaError> {
        let source = self.source.read(self.resampling.needed(&frames))?;
        Ok(self.resampling.apply(frames, source))
    }
}

impl Source<'_> {
    fn read(&mut self, range: Range<usize>) -> Result<&[[f32; 2]], MediaError> {
        match self {
            Self::Recording(recording) => recording.read(range),
            Self::Nested(nested) => nested.read(range),
        }
    }

    fn close(&mut self) {
        match self {
            Self::Recording(recording) => recording.close(),
            Self::Nested(nested) => nested.opened = None,
        }
    }
}

struct Nested<'a> {
    scene: Scene<'a>,
    sequence: &'a Sequence,
    clean: bool,
    first: usize,
    length: usize,
    opened: Option<(Layers<'a>, Tape)>,
}

impl<'a> Nested<'a> {
    fn new(scene: Scene<'a>, sequence: &'a Sequence, range: TimeRange, clean: bool) -> Self {
        let first = frames(range.start());
        Self {
            scene,
            sequence,
            clean,
            first,
            length: frames(range.end()) - first,
            opened: None,
        }
    }

    fn read(&mut self, range: Range<usize>) -> Result<&[[f32; 2]], MediaError> {
        let range = self.first + range.start..self.first + range.end;
        let (layers, tape) = self.opened.get_or_insert_with(|| {
            let at = range.start / SOUND_BLOCK * SOUND_BLOCK;
            let (tracks, length) = (self.sequence.tracks(), self.sequence.duration());
            let layers = Layers::starting(self.scene, tracks, length, self.clean, at);
            (layers, Tape::starting(at))
        });
        tape.forget(range.start);
        while tape.end() < range.end {
            let at = layers.at;
            match layers.next_block()? {
                Some(block) => tape.write(signed(at), &block),
                None => tape.silence(range.end),
            }
        }
        Ok(tape.get(range))
    }
}

#[cfg(test)]
mod long;

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod whole;
