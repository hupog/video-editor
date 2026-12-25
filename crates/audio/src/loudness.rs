use crate::{SAMPLE_RATE, limit};
use ebur128::{EbuR128, Mode};

const CLOSE_ENOUGH: f64 = 0.2;
const LARGEST_GAIN_DB: f64 = 18.0;
const ROUNDS: usize = 4;

pub fn loudness(samples: &[[f32; 2]]) -> Option<f64> {
    let mut meter = EbuR128::new(2, SAMPLE_RATE, Mode::I).ok()?;
    meter.add_frames_f32(samples.as_flattened()).ok()?;
    meter
        .loudness_global()
        .ok()
        .filter(|level| level.is_finite())
}

pub fn normalize(samples: &mut [[f32; 2]], target: f64) {
    let original = samples.to_vec();
    let mut gain_db = 0.0_f64;
    for _ in 0..ROUNDS {
        let Some(level) = loudness(samples) else {
            return;
        };
        let missing = target - level;
        let next = (gain_db + missing).min(LARGEST_GAIN_DB);
        if missing.abs() < CLOSE_ENOUGH || (next - gain_db).abs() < CLOSE_ENOUGH {
            return;
        }
        gain_db = next;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a gain needs no more than f32 precision"
        )]
        let gain = 10_f64.powf(gain_db / 20.0) as f32;
        for (to, from) in samples.iter_mut().zip(&original) {
            *to = from.map(|value| value * gain);
        }
        limit(samples);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(peak: f32) -> Vec<[f32; 2]> {
        (0..SAMPLE_RATE * 6)
            .map(|index| {
                let index = f32::from(u16::try_from(index % 48_000).unwrap());
                let word = (index / 48_000.0 * 25.0).sin().abs();
                [(index * 0.06).sin() * word * peak; 2]
            })
            .collect()
    }

    #[test]
    fn quiet_and_loud_videos_end_at_the_same_level_without_clipping() {
        for peak in [0.08, 0.3, 0.95] {
            let mut samples = talk(peak);
            normalize(&mut samples, -14.0);
            let level = loudness(&samples).unwrap();
            assert!((level + 14.0).abs() <= 1.0, "{level} from {peak}");
            assert!(samples.iter().flatten().all(|value| value.abs() < 1.0));
        }
    }

    #[test]
    fn silence_stays_silent_and_noise_is_not_blown_up() {
        let mut silence = vec![[0.0; 2]; 48_000];
        normalize(&mut silence, -14.0);
        assert!(
            silence
                .iter()
                .flatten()
                .all(|value| value.abs() < f32::EPSILON)
        );
        let mut faint = talk(0.001);
        normalize(&mut faint, -14.0);
        assert!(faint.iter().flatten().all(|value| value.abs() < 0.01));
    }
}
