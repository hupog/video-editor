use std::ops::Range;

#[derive(Debug, Default)]
pub struct Tape {
    start: usize,
    samples: Vec<[f32; 2]>,
}

impl Tape {
    pub const fn starting(start: usize) -> Self {
        Self {
            start,
            samples: Vec::new(),
        }
    }

    pub const fn end(&self) -> usize {
        self.start + self.samples.len()
    }

    pub fn forget(&mut self, before: usize) {
        let gone = before.saturating_sub(self.start).min(self.samples.len());
        self.samples.drain(..gone);
        self.start = self.start.max(before);
    }

    pub fn silence(&mut self, until: usize) {
        let length = until.saturating_sub(self.start).max(self.samples.len());
        self.samples.resize(length, [0.0; 2]);
    }

    pub fn write(&mut self, at: i64, samples: &[[f32; 2]]) {
        let start = i64::try_from(self.start).unwrap_or(i64::MAX);
        let missed = usize::try_from(start.saturating_sub(at)).unwrap_or(0);
        let Some(samples) = samples.get(missed..).filter(|left| !left.is_empty()) else {
            return;
        };
        let at = usize::try_from(at).unwrap_or(0).max(self.start);
        self.silence(at + samples.len());
        self.samples[at - self.start..][..samples.len()].copy_from_slice(samples);
    }

    pub fn get(&self, range: Range<usize>) -> &[[f32; 2]] {
        let inside = |at: usize| at.saturating_sub(self.start).min(self.samples.len());
        &self.samples[inside(range.start)..inside(range.end)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_keep_their_place_when_the_beginning_is_forgotten() {
        let mut tape = Tape::starting(10);
        tape.write(8, &[[1.0; 2], [2.0; 2], [3.0; 2], [4.0; 2]]);
        assert_eq!(tape.get(10..12), [[3.0; 2], [4.0; 2]]);
        tape.forget(11);
        tape.write(13, &[[5.0; 2]]);
        assert_eq!(tape.get(11..14), [[4.0; 2], [0.0; 2], [5.0; 2]]);
        tape.forget(20);
        tape.write(12, &[[6.0; 2]; 3]);
        assert_eq!((tape.end(), tape.get(20..30).len()), (20, 0));
    }
}
