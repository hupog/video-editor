mod paced;
mod recording;
mod strip;

use audio::{
    BlockLevels, Ducking, Heard, SOUND_BLOCK, SoundBlock, Tape, frames, heard_clips, limit,
    mix_clip, peaks,
};
use domain::{
    Asset, AssetId, CancelFlag, Content, MediaError, Sequence, TimeCode, TimeRange, Timeline, Track,
};
use paced::Timing;
use recording::Recording;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use strip::{Insert, Strip};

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
    pub(crate) metered: bool,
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

    pub(crate) fn next_measured(&mut self) -> Result<Option<SoundBlock>, MediaError> {
        let block = self.next_block()?;
        Ok(block.map(|samples| SoundBlock {
            samples,
            levels: std::mem::take(&mut self.layers.levels),
        }))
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
    tracks: &'a [Track],
    voices: Vec<Voice<'a>>,
    lowered: Vec<Voice<'a>>,
    strips: Vec<Strip>,
    ducking: Option<Ducking>,
    ahead: Tape,
    at: usize,
    wanted: usize,
    length: usize,
    metered: bool,
    levels: BlockLevels,
}

impl<'a> Layers<'a> {
    fn starting(
        scene: Scene<'a>,
        tracks: &'a [Track],
        length: TimeCode,
        clean: bool,
        wanted: usize,
    ) -> Self {
        let inner = Scene {
            metered: false,
            ..scene
        };
        let (lowered, voices): (Vec<_>, Vec<_>) = heard_clips(scene.timeline, tracks)
            .into_iter()
            .filter_map(|heard| Voice::of(inner, heard, clean))
            .partition(|voice| voice.heard.clip.sound.duck_db > 0.0);
        let at = wanted.saturating_sub(strip::settling(tracks)) / SOUND_BLOCK * SOUND_BLOCK;
        let first = if lowered.is_empty() {
            at
        } else {
            at.saturating_sub(Ducking::BEHIND)
        };
        let heard: HashSet<_> = voices
            .iter()
            .chain(&lowered)
            .map(|voice| voice.heard.track)
            .collect();
        Self {
            tracks,
            strips: Strip::of(tracks, &heard, scene.metered, first),
            ducking: (!lowered.is_empty()).then(|| Ducking::starting(first)),
            voices,
            lowered,
            ahead: Tape::starting(first),
            at,
            wanted,
            length: frames(length),
            metered: scene.metered,
            levels: BlockLevels::default(),
        }
    }

    fn next_block(&mut self) -> Result<Option<Vec<[f32; 2]>>, MediaError> {
        while self.at < self.wanted.min(self.length) {
            self.mix_block()?;
        }
        if self.at >= self.length {
            return Ok(None);
        }
        self.mix_block().map(Some)
    }

    fn mix_block(&mut self) -> Result<Vec<[f32; 2]>, MediaError> {
        let end = (self.at + SOUND_BLOCK).min(self.length);
        let heard = self.ducking.as_ref().map_or(0, |_| Ducking::AHEAD);
        self.listen((end + heard).min(self.length))?;
        let mut output = self.ahead.get(self.at..end).to_vec();
        let mut mixing = Mixing::new(&self.strips, output.len());
        for voice in &mut self.lowered {
            mixing.add(voice, self.ducking.as_ref(), self.at, &mut output)?;
        }
        self.levels.tracks.clear();
        for (strip, lowered) in self.strips.iter_mut().zip(&mixing.sums) {
            let samples = strip.take(self.at..end, lowered);
            if strip.has_effects() {
                strip::add(&mut output, &samples, 1.0);
            }
            if self.metered {
                let id = self.tracks[strip.track].id;
                self.levels.tracks.push((id, peaks(&samples)));
            }
        }
        if self.metered {
            self.levels.master = peaks(&output);
        }
        self.ahead.forget(end);
        if let Some(ducking) = &mut self.ducking {
            ducking.forget(end.saturating_sub(SOUND_BLOCK));
        }
        self.at = end;
        Ok(output)
    }

    fn listen(&mut self, until: usize) -> Result<(), MediaError> {
        while self.ahead.end() < until {
            let start = self.ahead.end();
            let end = (start + SOUND_BLOCK).min(until);
            let mut mixed = vec![[0.0; 2]; end - start];
            let mut mixing = Mixing::new(&self.strips, end - start);
            for voice in &mut self.voices {
                mixing.add(voice, None, start, &mut mixed)?;
            }
            self.ahead.write(signed(start), &mixed);
            for (strip, sum) in self.strips.iter_mut().zip(&mixing.sums) {
                strip.sum.write(signed(start), sum);
                if strip.has_effects() && self.ducking.is_some() {
                    strip::add(&mut mixed, sum, strip.gain());
                }
            }
            if let Some(ducking) = &mut self.ducking {
                ducking.hear(&mixed);
            }
        }
        Ok(())
    }
}

struct Mixing {
    places: Vec<(usize, bool)>,
    sums: Vec<Vec<[f32; 2]>>,
    own: Vec<[f32; 2]>,
}

impl Mixing {
    fn new(strips: &[Strip], length: usize) -> Self {
        let places = strips.iter();
        Self {
            places: places
                .map(|strip| (strip.track, strip.has_effects()))
                .collect(),
            sums: vec![vec![[0.0; 2]; length]; strips.len()],
            own: Vec::new(),
        }
    }

    fn add(
        &mut self,
        voice: &mut Voice<'_>,
        ducking: Option<&Ducking>,
        at: usize,
        output: &mut [[f32; 2]],
    ) -> Result<(), MediaError> {
        let mut places = self.places.iter();
        let Some(index) = places.position(|(track, _)| *track == voice.heard.track) else {
            return voice.add(ducking, at, output).map(drop);
        };
        self.own.clear();
        self.own.resize(output.len(), [0.0; 2]);
        if voice.add(ducking, at, &mut self.own)? {
            strip::add(&mut self.sums[index], &self.own, 1.0);
            if !self.places[index].1 {
                strip::add(output, &self.own, 1.0);
            }
        }
        Ok(())
    }
}

fn signed(frame: usize) -> i64 {
    i64::try_from(frame).unwrap_or(i64::MAX)
}

struct Voice<'a> {
    heard: Heard<'a>,
    timing: Timing<'a>,
    source: Source<'a>,
    insert: Option<Insert>,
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
            insert: Insert::of(&heard.clip.sound.effects),
            timing: Timing::of(heard.clip, length),
            heard,
            source,
        })
    }

    fn add(
        &mut self,
        ducking: Option<&Ducking>,
        at: usize,
        output: &mut [[f32; 2]],
    ) -> Result<bool, MediaError> {
        let window = at..at + output.len();
        let tail = self.insert.as_ref().map_or(0, |insert| insert.tail);
        let length = self.timing.length() + tail;
        let Some(all) = self.heard.frames_in(&window, length) else {
            self.close();
            return Ok(false);
        };
        let step = self.timing.step();
        for start in all.clone().step_by(step) {
            let frames = start..(start + step).min(all.end);
            let samples = self.samples(frames.clone())?;
            mix_clip(&self.heard, frames, &samples, ducking, at, output);
        }
        Ok(true)
    }

    fn samples(&mut self, frames: Range<usize>) -> Result<Vec<[f32; 2]>, MediaError> {
        let Some(mut insert) = self.insert.take() else {
            return self.untouched(frames);
        };
        let step = self.timing.step();
        let mut from = insert.start(frames.start);
        let mut heard = Vec::new();
        while from < frames.end {
            let limit = if from < frames.start {
                frames.start
            } else {
                frames.end
            };
            let part = from..(from + step).min(limit);
            let mut samples = self.untouched(part.clone())?;
            insert.process(&part, &mut samples);
            if part.start >= frames.start {
                heard.append(&mut samples);
            }
            from = part.end;
        }
        self.insert = Some(insert);
        Ok(heard)
    }

    fn untouched(&mut self, frames: Range<usize>) -> Result<Vec<[f32; 2]>, MediaError> {
        let length = self.timing.length();
        let wanted = frames.len();
        let known = frames.start.min(length)..frames.end.min(length);
        if known.is_empty() {
            self.close();
            return Ok(vec![[0.0; 2]; wanted]);
        }
        let mut samples = self.timing.samples(known, &mut self.source)?;
        samples.resize(wanted, [0.0; 2]);
        Ok(samples)
    }

    fn close(&mut self) {
        self.source.close();
        self.timing.close();
    }
}

impl Source<'_> {
    fn settling(&self) -> usize {
        match self {
            Self::Recording(_) => 0,
            Self::Nested(nested) => strip::whole_settling(nested.sequence.tracks()),
        }
    }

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
            let at = layers.at.max(layers.wanted);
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
mod moving;

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod whole;

#[cfg(test)]
mod worked;
