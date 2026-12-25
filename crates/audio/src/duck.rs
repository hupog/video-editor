const WINDOW: usize = 480;
const SPEECH_LEVEL: f32 = 0.015;
const LOWERING: usize = 15;
const WAITING: usize = 40;
const RAISING: usize = 50;

pub struct Ducking {
    amounts: Vec<f32>,
}

fn is_loud(window: &[[f32; 2]]) -> bool {
    let energy: f32 = window.iter().flatten().map(|value| value * value).sum();
    let samples = u16::try_from(window.len() * 2).map_or(f32::MAX, f32::from);
    energy > SPEECH_LEVEL * SPEECH_LEVEL * samples
}

#[expect(
    clippy::cast_precision_loss,
    reason = "ramps last less than a hundred windows"
)]
fn ramp(distance: usize, length: usize) -> f32 {
    (1.0 - distance as f32 / length as f32).max(0.0)
}

impl Ducking {
    pub fn under(voice: &[[f32; 2]]) -> Self {
        let mut amounts: Vec<f32> = voice
            .chunks(WINDOW)
            .map(|window| f32::from(u8::from(is_loud(window))))
            .collect();
        let mut since = usize::MAX;
        for amount in &mut amounts {
            since = if *amount > 0.0 {
                0
            } else {
                since.saturating_add(1)
            };
            *amount = ramp(since.saturating_sub(WAITING), RAISING);
        }
        let mut until = usize::MAX;
        for amount in amounts.iter_mut().rev() {
            until = if *amount >= 1.0 {
                0
            } else {
                until.saturating_add(1)
            };
            *amount = amount.max(ramp(until, LOWERING));
        }
        Self { amounts }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "positions inside one window are small"
    )]
    pub(crate) fn gain(&self, frame: usize, decibels: f32) -> f32 {
        let at = |window: usize| self.amounts.get(window).copied().unwrap_or(0.0);
        let (window, part) = (frame / WINDOW, (frame % WINDOW) as f32 / WINDOW as f32);
        let amount = at(window) + (at(window + 1) - at(window)) * part;
        10_f32.powf(-decibels * amount / 20.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = 48_000;

    fn voice() -> Vec<[f32; 2]> {
        let mut voice = vec![[0.0; 2]; 5 * SECOND];
        voice[2 * SECOND..3 * SECOND].fill([0.2; 2]);
        voice
    }

    #[test]
    fn music_is_low_from_the_first_word_and_comes_back_after_the_last() {
        let ducking = Ducking::under(&voice());
        let gain = |tenths: usize| ducking.gain(tenths * SECOND / 10, 20.0);
        assert!((gain(10) - 1.0).abs() < 1e-4);
        assert!((gain(18) - 1.0).abs() < 1e-4);
        assert!(gain(19) < 0.9 && gain(19) > 0.1);
        for speaking in [20, 25, 29, 33] {
            assert!((gain(speaking) - 0.1).abs() < 1e-3, "{speaking}");
        }
        assert!(gain(37) > 0.15 && gain(37) < 0.9);
        assert!((gain(41) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn background_noise_and_silence_do_not_lower_the_music() {
        let quiet = vec![[0.005; 2]; SECOND];
        assert!((Ducking::under(&quiet).gain(SECOND / 2, 20.0) - 1.0).abs() < 1e-6);
        assert!((Ducking::under(&[]).gain(SECOND, 20.0) - 1.0).abs() < 1e-6);
    }
}
