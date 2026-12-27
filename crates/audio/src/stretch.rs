use crate::Tape;
use std::ops::Range;

const HOP: usize = 720;
const SEARCH: usize = 576;
const COARSE: usize = 4;

type Sound = Vec<[f32; 2]>;

pub struct Stretcher {
    next: usize,
    previous: Option<usize>,
    falling: Sound,
    ready: Tape,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a window has a few hundred samples"
)]
fn rising(index: usize) -> f32 {
    let turn = std::f32::consts::PI * (index as f32 + 0.5) / HOP as f32;
    0.5 - 0.5 * turn.cos()
}

fn mono(sound: &[[f32; 2]]) -> Vec<f32> {
    sound.iter().map(|[left, right]| left + right).collect()
}

fn likeness(wanted: &[f32], offered: &[f32], step: usize) -> f32 {
    let (mut shared, mut energy) = (0.0, 1e-6);
    for (own, other) in wanted.iter().zip(offered).step_by(step) {
        shared += own * other;
        energy += other * other;
    }
    shared / f32::sqrt(energy)
}

fn best(
    wanted: &[f32],
    offered: &[f32],
    offsets: impl Iterator<Item = usize>,
    step: usize,
) -> usize {
    let mut found = (0, f32::NEG_INFINITY);
    for offset in offsets {
        let value = likeness(wanted, offered.get(offset..).unwrap_or_default(), step);
        if value > found.1 {
            found = (offset, value);
        }
    }
    found.0
}

impl Stretcher {
    pub fn starting(at: usize) -> Self {
        let next = (at / HOP).saturating_sub(1);
        Self {
            next,
            previous: None,
            falling: vec![[0.0; 2]; HOP],
            ready: Tape::starting(next * HOP),
        }
    }

    pub fn read<E>(
        &mut self,
        range: Range<usize>,
        position: impl Fn(usize) -> usize,
        mut source: impl FnMut(Range<usize>) -> Result<Sound, E>,
    ) -> Result<Sound, E> {
        self.ready.forget(range.start);
        while self.ready.end() < range.end {
            let at = self.next * HOP;
            let wanted = position(at);
            let first = wanted.saturating_sub(SEARCH);
            let from = self.previous.map_or(first, |own| first.min(own + HOP));
            let to = self.previous.map_or(0, |own| own + 2 * HOP);
            let sound = source(from..to.max(wanted + SEARCH + 2 * HOP))?;
            let start = self.aligned(wanted, from, &sound);
            let grain = &sound[start - from..][..2 * HOP];
            let is_first = self.previous.is_none();
            let mixed: Sound = (0..HOP)
                .map(|index| {
                    let weight = if is_first { 1.0 } else { rising(index) };
                    let (new, old) = (grain[index], self.falling[index]);
                    [0, 1].map(|channel| new[channel] * weight + old[channel])
                })
                .collect();
            self.falling = (0..HOP)
                .map(|index| {
                    let weight = 1.0 - rising(index);
                    grain[HOP + index].map(|value| value * weight)
                })
                .collect();
            self.ready
                .write(i64::try_from(at).unwrap_or(i64::MAX), &mixed);
            self.previous = Some(start);
            self.next += 1;
        }
        Ok(self.ready.get(range).to_vec())
    }

    fn aligned(&self, wanted: usize, from: usize, sound: &[[f32; 2]]) -> usize {
        let Some(previous) = self.previous else {
            return wanted;
        };
        let first = wanted.saturating_sub(SEARCH);
        let sound = mono(sound);
        let goes_on = &sound[previous + HOP - from..][..HOP];
        let offered = &sound[first - from..];
        let last = wanted + SEARCH - first;
        let near = best(goes_on, offered, (0..=last).step_by(COARSE), COARSE);
        let around = near.saturating_sub(COARSE)..=(near + COARSE).min(last);
        first + best(goes_on, offered, around, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    fn tone(frequency: f32) -> impl Fn(usize) -> f32 {
        move |frame| {
            let at = f32::from(u16::try_from(frame % 48_000).unwrap()) / 48_000.0;
            (at * frequency * std::f32::consts::TAU).sin() * 0.5
        }
    }

    fn stretched(
        sound: impl Fn(usize) -> f32,
        rate: (usize, usize),
        range: Range<usize>,
        step: usize,
    ) -> Vec<f32> {
        let mut stretcher = Stretcher::starting(range.start);
        range
            .clone()
            .step_by(step)
            .flat_map(|start| {
                stretcher
                    .read(
                        start..(start + step).min(range.end),
                        |frame| frame * rate.0 / rate.1,
                        |range| Ok::<_, Infallible>(range.map(|frame| [sound(frame); 2]).collect()),
                    )
                    .unwrap()
            })
            .map(|[left, _]| left)
            .collect()
    }

    fn crossings(sound: &[f32]) -> usize {
        sound
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count()
    }

    #[test]
    fn the_pitch_and_the_loudness_stay_at_any_speed() {
        for rate in [(1, 2), (3, 4), (1, 1), (3, 2), (2, 1)] {
            let sound = stretched(tone(200.0), rate, 0..48_000, 12_000);
            assert_eq!(sound.len(), 48_000);
            let heard = crossings(&sound);
            assert!((198..=202).contains(&heard), "{rate:?}: {heard}");
            for window in sound[1000..].as_chunks::<480>().0 {
                let top = window.iter().copied().fold(0.0, f32::max);
                assert!((0.42..0.56).contains(&top), "{rate:?}: {top}");
            }
        }
    }

    #[test]
    fn at_the_normal_speed_the_sound_does_not_change() {
        let sound = stretched(tone(310.0), (1, 1), 0..9600, 1000);
        for (frame, value) in sound.iter().enumerate() {
            assert!((value - tone(310.0)(frame)).abs() < 1e-3, "{frame}");
        }
    }

    #[test]
    fn the_size_of_the_pieces_does_not_matter() {
        let whole = stretched(tone(150.0), (3, 2), 0..20_000, 20_000);
        assert_eq!(whole, stretched(tone(150.0), (3, 2), 0..20_000, 777));
    }

    #[test]
    fn it_can_start_in_the_middle() {
        let sound = stretched(tone(200.0), (3, 2), 24_000..48_000, 4000);
        assert!((98..=102).contains(&crossings(&sound)));
        let top = sound[..480].iter().copied().fold(0.0, f32::max);
        assert!(top > 0.42, "{top}");
    }
}
