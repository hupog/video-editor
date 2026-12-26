use super::Source;
use audio::{Resampling, SAMPLE_RATE, SOUND_BLOCK, Stretcher, frames, time_of};
use domain::{Clip, Direction, MediaError};
use std::ops::Range;

const REVERSED: usize = 2 * SAMPLE_RATE as usize;
const STRIDE: usize = 64;
const STRIDE_FRAMES: f64 = 64.0;

pub(super) enum Timing<'a> {
    Even(Resampling),
    Paced(Paced<'a>),
}

pub(super) struct Paced<'a> {
    clip: &'a Clip,
    source: usize,
    stretcher: Option<Stretcher>,
    chunk: Option<Chunk>,
}

struct Chunk {
    range: Range<usize>,
    samples: Vec<[f32; 2]>,
}

impl<'a> Timing<'a> {
    pub(super) fn of(clip: &'a Clip, source: usize) -> Self {
        let is_changed = clip.speed().is_some_and(|speed| speed.num() != speed.den());
        if clip.pace.is_steady() && !(clip.pace.keep_pitch && is_changed) {
            Self::Even(Resampling::new(source, frames(clip.duration)))
        } else {
            Self::Paced(Paced {
                clip,
                source,
                stretcher: None,
                chunk: None,
            })
        }
    }

    pub(super) fn length(&self) -> usize {
        match self {
            Self::Even(resampling) => resampling.length(),
            Self::Paced(paced) => frames(paced.clip.duration),
        }
    }

    pub(super) fn step(&self) -> usize {
        match self {
            Self::Even(resampling) => resampling.within(SOUND_BLOCK),
            Self::Paced(_) => SOUND_BLOCK / 8,
        }
    }

    pub(super) fn close(&mut self) {
        if let Self::Paced(paced) = self {
            paced.stretcher = None;
            paced.chunk = None;
        }
    }

    pub(super) fn samples(
        &mut self,
        frames: Range<usize>,
        source: &mut Source<'_>,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        match self {
            Self::Even(resampling) => {
                let read = source.read(resampling.needed(&frames))?;
                Ok(resampling.apply(frames, read))
            }
            Self::Paced(paced) => paced.samples(frames, source),
        }
    }
}

fn played(clip: &Clip, frame: usize) -> f64 {
    clip.consumed(time_of(frame)).as_seconds() * f64::from(SAMPLE_RATE)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a played position is positive and far below the limit"
)]
const fn whole(position: f64) -> usize {
    position.max(0.0) as usize
}

impl Paced<'_> {
    fn samples(
        &mut self,
        frames: Range<usize>,
        source: &mut Source<'_>,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        if !self.clip.pace.keep_pitch {
            return self.resampled(&frames, source);
        }
        let mut stretcher = self
            .stretcher
            .take()
            .unwrap_or_else(|| Stretcher::starting(frames.start));
        let clip = self.clip;
        let samples = stretcher.read(
            frames,
            |frame| whole(played(clip, frame)),
            |range| self.fetch(range, source),
        )?;
        self.stretcher = Some(stretcher);
        Ok(samples)
    }

    fn resampled(
        &mut self,
        frames: &Range<usize>,
        source: &mut Source<'_>,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let first = whole(played(self.clip, frames.start / STRIDE * STRIDE));
        let last = whole(played(self.clip, frames.end.next_multiple_of(STRIDE))) + 2;
        let read = self.fetch(first..last, source)?;
        let mut samples = Vec::with_capacity(frames.len());
        let mut at = frames.start;
        while at < frames.end {
            let block = at / STRIDE * STRIDE;
            let (from, to) = (played(self.clip, block), played(self.clip, block + STRIDE));
            let end = (block + STRIDE).min(frames.end);
            samples.extend((at..end).map(|frame| {
                let part = f64::from(u32::try_from(frame - block).unwrap_or(0));
                let position = from + (to - from) * part / STRIDE_FRAMES;
                between(&read, first, position)
            }));
            at = end;
        }
        Ok(samples)
    }

    fn fetch(
        &mut self,
        range: Range<usize>,
        source: &mut Source<'_>,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let length = range.len();
        let inside = range.start.min(self.source)..range.end.min(self.source);
        let mut samples = if inside.is_empty() {
            Vec::new()
        } else if self.clip.pace.direction == Direction::Backward {
            self.reversed(&inside, source)?
        } else {
            source.read(inside)?.to_vec()
        };
        samples.resize(length, [0.0; 2]);
        Ok(samples)
    }

    fn reversed(
        &mut self,
        range: &Range<usize>,
        source: &mut Source<'_>,
    ) -> Result<Vec<[f32; 2]>, MediaError> {
        let wanted = self.source - range.end..self.source - range.start;
        let is_ready = self.chunk.as_ref().is_some_and(|chunk| {
            chunk.range.start <= wanted.start && wanted.end <= chunk.range.end
        });
        if !is_ready {
            let start = wanted
                .end
                .saturating_sub(REVERSED.max(source.settling()))
                .min(wanted.start);
            source.close();
            let samples = source.read(start..wanted.end)?.to_vec();
            source.close();
            self.chunk = Some(Chunk {
                range: start..wanted.end,
                samples,
            });
        }
        let Some(chunk) = &self.chunk else {
            return Ok(Vec::new());
        };
        let first = wanted.start - chunk.range.start;
        let mut samples: Vec<_> = (first..first + wanted.len())
            .map(|index| chunk.samples.get(index).copied().unwrap_or_default())
            .collect();
        samples.reverse();
        Ok(samples)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a fraction needs no more than f32 precision"
)]
fn between(samples: &[[f32; 2]], first: usize, position: f64) -> [f32; 2] {
    let left = whole(position);
    let at = |frame: usize| {
        let index = frame.saturating_sub(first);
        samples.get(index).copied().unwrap_or_default()
    };
    let (from, to) = (at(left), at(left + 1));
    let part = position.fract() as f32;
    [0, 1].map(|channel| from[channel] + (to[channel] - from[channel]) * part)
}
