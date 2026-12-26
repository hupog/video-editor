use crate::{SAMPLE_RATE, limit};
use ebur128::{EbuR128, Mode};

const CLOSE_ENOUGH: f64 = 0.2;
const LARGEST_GAIN_DB: f64 = 18.0;
const ROUNDS: usize = 4;

pub struct LoudnessMeter {
    meter: Option<EbuR128>,
}

impl Default for LoudnessMeter {
    fn default() -> Self {
        Self {
            meter: EbuR128::new(2, SAMPLE_RATE, Mode::I).ok(),
        }
    }
}

impl LoudnessMeter {
    pub fn add(&mut self, samples: &[[f32; 2]]) {
        let added = |meter: &mut EbuR128| meter.add_frames_f32(samples.as_flattened()).is_ok();
        self.meter = self.meter.take_if(added);
    }

    pub fn level(&self) -> Option<f64> {
        let level = self.meter.as_ref()?.loudness_global().ok()?;
        level.is_finite().then_some(level)
    }
}

pub fn gain_for<E>(
    target: f64,
    mut measure: impl FnMut(Option<f32>) -> Result<Option<f64>, E>,
) -> Result<Option<f32>, E> {
    let (mut gain, mut gain_db) = (None, 0.0_f64);
    for _ in 0..ROUNDS {
        let Some(level) = measure(gain)? else {
            break;
        };
        let missing = target - level;
        let next = (gain_db + missing).min(LARGEST_GAIN_DB);
        if missing.abs() < CLOSE_ENOUGH || (next - gain_db).abs() < CLOSE_ENOUGH {
            break;
        }
        gain_db = next;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a gain needs no more than f32 precision"
        )]
        let factor = 10_f64.powf(gain_db / 20.0) as f32;
        gain = Some(factor);
    }
    Ok(gain)
}

pub fn amplify(samples: &mut [[f32; 2]], gain: f32) {
    for value in samples.iter_mut().flatten() {
        *value *= gain;
    }
    limit(samples);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    fn loudness(samples: &[[f32; 2]]) -> Option<f64> {
        let mut meter = LoudnessMeter::default();
        for part in samples.chunks(12_000) {
            meter.add(part);
        }
        meter.level()
    }

    fn normalize(samples: &mut [[f32; 2]], target: f64) {
        let gain = gain_for(target, |gain| {
            let mut changed = samples.to_vec();
            if let Some(gain) = gain {
                amplify(&mut changed, gain);
            }
            Ok::<_, Infallible>(loudness(&changed))
        });
        if let Ok(Some(gain)) = gain {
            amplify(samples, gain);
        }
    }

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

    #[test]
    fn the_level_does_not_depend_on_the_size_of_the_parts() {
        let samples = talk(0.4);
        let mut whole = LoudnessMeter::default();
        whole.add(&samples);
        assert_eq!(whole.level(), loudness(&samples));
    }
}
