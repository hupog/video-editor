use std::ops::Range;

const SAME_LENGTH: usize = 2;

#[derive(Clone, Copy, Debug)]
pub struct Resampling {
    source: usize,
    length: usize,
}

impl Resampling {
    pub const fn new(source: usize, length: usize) -> Self {
        Self { source, length }
    }

    const fn is_plain(&self) -> bool {
        self.source.abs_diff(self.length) <= SAME_LENGTH || self.source == 0
    }

    pub fn length(&self) -> usize {
        if self.is_plain() {
            self.source.min(self.length)
        } else {
            self.length
        }
    }

    pub fn within(&self, budget: usize) -> usize {
        if self.is_plain() {
            return budget;
        }
        (budget * self.length / self.source).clamp(1, budget)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "positions stay far below the f64 integer limit"
    )]
    fn position(&self, frame: usize) -> f64 {
        frame as f64 * (self.source as f64 / self.length.max(1) as f64)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positions are positive and inside the source"
    )]
    fn neighbours(&self, frame: usize) -> (usize, usize) {
        let left = self.position(frame) as usize;
        let last = self.source - 1;
        (left.min(last), (left + 1).min(last))
    }

    pub fn needed(&self, frames: &Range<usize>) -> Range<usize> {
        if self.is_plain() || frames.is_empty() {
            return frames.clone();
        }
        self.neighbours(frames.start).0..self.neighbours(frames.end - 1).1 + 1
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "a fraction needs no more than f32 precision"
    )]
    pub fn apply(&self, frames: Range<usize>, source: &[[f32; 2]]) -> Vec<[f32; 2]> {
        if self.is_plain() {
            return source.to_vec();
        }
        let first = self.needed(&frames).start;
        frames
            .map(|frame| {
                let (left, right) = self.neighbours(frame);
                let (left, right) = (source[left - first], source[right - first]);
                let part = self.position(frame).fract() as f32;
                [0, 1].map(|channel| left[channel] + (right[channel] - left[channel]) * part)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(length: u16) -> Vec<[f32; 2]> {
        (0..length)
            .map(|index| [f32::from(index), -f32::from(index)])
            .collect()
    }

    #[test]
    fn a_faster_sound_uses_all_its_source() {
        let resampling = Resampling::new(4000, 2000);
        let whole = resampling.apply(0..2000, &source(4000));
        assert_eq!((whole.len(), whole[1999]), (2000, [3998.0, -3998.0]));
    }

    #[test]
    fn pieces_of_any_size_join_without_a_seam() {
        for (from, to) in [(3000, 2100), (700, 2000), (1501, 1500), (1500, 1502)] {
            let source = source(from);
            let resampling = Resampling::new(usize::from(from), to);
            let length = resampling.length();
            let whole = resampling.apply(0..length, &source[..resampling.needed(&(0..length)).end]);
            let joined: Vec<_> = (0..length)
                .step_by(97)
                .flat_map(|start| {
                    let frames = start..(start + 97).min(length);
                    let needed = resampling.needed(&frames);
                    resampling.apply(frames, &source[needed])
                })
                .collect();
            assert_eq!(whole, joined);
        }
    }
}
