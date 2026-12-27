use std::collections::VecDeque;

const WINDOW: usize = 480;
const SPEECH_LEVEL: f32 = 0.015;
const LOWERING: usize = 15;
const WAITING: usize = 40;
const RAISING: usize = 50;

#[derive(Debug)]
pub struct Ducking {
    first: usize,
    amounts: VecDeque<f32>,
    since: usize,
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
    pub const AHEAD: usize = (LOWERING + 1) * WINDOW;
    pub const BEHIND: usize = (WAITING + RAISING + 1) * WINDOW;

    pub const fn starting(frame: usize) -> Self {
        Self {
            first: frame / WINDOW,
            amounts: VecDeque::new(),
            since: usize::MAX,
        }
    }

    pub fn hear(&mut self, voice: &[[f32; 2]]) {
        for window in voice.chunks(WINDOW) {
            self.since = if is_loud(window) {
                0
            } else {
                self.since.saturating_add(1)
            };
            let amount = ramp(self.since.saturating_sub(WAITING), RAISING);
            self.amounts.push_back(amount);
        }
    }

    pub fn forget(&mut self, before: usize) {
        let gone = (before / WINDOW)
            .saturating_sub(self.first)
            .min(self.amounts.len());
        self.amounts.drain(..gone);
        self.first += gone;
    }

    fn amount(&self, window: usize) -> f32 {
        let Some(index) = window.checked_sub(self.first) else {
            return 0.0;
        };
        let mut coming = self.amounts.iter().skip(index).take(LOWERING);
        let now = coming.clone().next().copied().unwrap_or(0.0);
        let next_loud = coming.position(|amount| *amount >= 1.0);
        next_loud.map_or(now, |distance| now.max(ramp(distance, LOWERING)))
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "positions inside one window are small"
    )]
    pub(crate) fn gain(&self, frame: usize, decibels: f32) -> f32 {
        let (window, part) = (frame / WINDOW, (frame % WINDOW) as f32 / WINDOW as f32);
        let amount = self.amount(window);
        let amount = amount + (self.amount(window + 1) - amount) * part;
        10_f32.powf(-decibels * amount / 20.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = 48_000;

    fn under(voice: &[[f32; 2]]) -> Ducking {
        let mut ducking = Ducking::starting(0);
        ducking.hear(voice);
        ducking
    }

    fn voice() -> Vec<[f32; 2]> {
        let mut voice = vec![[0.0; 2]; 5 * SECOND];
        voice[2 * SECOND..3 * SECOND].fill([0.2; 2]);
        voice
    }

    #[test]
    fn music_is_low_from_the_first_word_and_comes_back_after_the_last() {
        let ducking = under(&voice());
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
        assert!((under(&quiet).gain(SECOND / 2, 20.0) - 1.0).abs() < 1e-6);
        assert!((under(&[]).gain(SECOND, 20.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_later_start_that_heard_enough_lowers_the_music_by_the_same() {
        let voice = voice();
        let whole = under(&voice);
        for start in [2 * SECOND, 3 * SECOND + 4800, 4 * SECOND] {
            let heard = start - Ducking::BEHIND;
            let mut late = Ducking::starting(heard);
            late.hear(&voice[heard..start + SECOND / 2 + Ducking::AHEAD]);
            late.forget(start);
            for frame in (start..start + SECOND / 2).step_by(100) {
                let gains = [&whole, &late].map(|ducking| ducking.gain(frame, 20.0).to_bits());
                assert_eq!(gains[0], gains[1], "{frame}");
            }
        }
    }
}
