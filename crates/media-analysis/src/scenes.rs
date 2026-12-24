use domain::TimeCode;

const BINS: usize = 32;
const CUT: f32 = 0.35;
const BRIGHTNESS_SHIFT: f32 = 0.04;
const CONTRAST: f32 = 3.0;
const SHORTEST: TimeCode = TimeCode::from_millis(500);

#[derive(Debug, Default)]
pub struct SceneDetector {
    previous: Option<[f32; BINS]>,
    average: f32,
    cuts: Vec<TimeCode>,
}

impl SceneDetector {
    pub fn push(&mut self, time: TimeCode, luma: &[u8], stride: usize, width: usize) {
        let current = histogram(luma, stride, width);
        if let Some(previous) = &self.previous {
            let change = previous
                .iter()
                .zip(&current)
                .map(|(before, after)| (before - after).abs())
                .sum::<f32>()
                / 2.0;
            let spaced = self.cuts.last().is_none_or(|last| time - *last >= SHORTEST);
            if change > CUT
                && shift(previous, &current) > BRIGHTNESS_SHIFT
                && change > self.average * CONTRAST
                && spaced
            {
                self.cuts.push(time);
            }
            self.average = self.average * 0.9 + change * 0.1;
        }
        self.previous = Some(current);
    }

    pub fn finish(self) -> Vec<TimeCode> {
        self.cuts
    }
}

#[expect(clippy::cast_precision_loss, reason = "the number of bins is tiny")]
fn shift(before: &[f32; BINS], after: &[f32; BINS]) -> f32 {
    let mut difference = 0.0_f32;
    let mut total = 0.0;
    for (before, after) in before.iter().zip(after) {
        difference += after - before;
        total += difference.abs();
    }
    total / BINS as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sample counts stay below the f32 integer limit"
)]
fn histogram(luma: &[u8], stride: usize, width: usize) -> [f32; BINS] {
    let mut counts = [0_u32; BINS];
    let mut total = 0_u32;
    for row in luma.chunks(stride.max(1)).step_by(8) {
        for value in row.iter().take(width).step_by(8) {
            counts[usize::from(*value) * BINS / 256] += 1;
            total += 1;
        }
    }
    counts.map(|count| count as f32 / total.max(1) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_abrupt_changes_are_cuts() {
        let mut detector = SceneDetector::default();
        for frame in 0..90_i64 {
            let level = match frame {
                0..30 => 40,
                30..60 => 200,
                _ => 200 - u8::try_from(frame - 60).unwrap(),
            };
            let time = TimeCode::from_millis(frame * 33);
            detector.push(time, &[level; 64 * 64], 64, 64);
        }
        assert_eq!(detector.finish(), [TimeCode::from_millis(990)]);
    }
}
