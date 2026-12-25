use domain::{TICKS_PER_SECOND, TimeCode};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

pub const SYNC_RATE: u32 = 16_000;
const WINDOW: usize = 512;
const HOP: u16 = 160;
const HOPS_PER_SECOND: usize = SYNC_RATE as usize / HOP as usize;
const BANDS: usize = 12;
const LOWEST_BIN: f32 = 6.0;
const HIGHEST_BIN: f32 = 200.0;
const MIN_OVERLAP: usize = 3 * HOPS_PER_SECOND;
const PEAK_WIDTH: usize = HOPS_PER_SECOND / 2;
const MIN_STRENGTH: f32 = 8.0;
const MIN_LEAD: f32 = 1.25;

pub struct SoundPrint {
    bands: Vec<Vec<f32>>,
}

struct Match {
    hops: f64,
    strength: f32,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "window and hop counts stay far below the f32 integer limit"
)]
const fn real(value: usize) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the edges are positive and below the window size"
)]
fn band_edges() -> [usize; BANDS + 1] {
    std::array::from_fn(|index| {
        let position = real(index) / real(BANDS);
        (LOWEST_BIN * (HIGHEST_BIN / LOWEST_BIN).powf(position)).round() as usize
    })
}

const fn usable(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn spectrum(fft: &dyn Fft<f32>, samples: impl Iterator<Item = f32>) -> Vec<Complex<f32>> {
    let mut buffer: Vec<_> = samples.map(|value| Complex::new(value, 0.0)).collect();
    buffer.resize(fft.len(), Complex::default());
    fft.process(&mut buffer);
    buffer
}

fn changes(energy: &[f32]) -> Vec<f32> {
    let mut sorted = energy.to_vec();
    sorted.sort_unstable_by(f32::total_cmp);
    let usual = sorted
        .get(sorted.len() / 2)
        .copied()
        .unwrap_or_default()
        .max(1e-9);
    let mut changes: Vec<_> = energy
        .windows(2)
        .map(|pair| ((pair[1] + usual) / (pair[0] + usual)).ln())
        .collect();
    let count = real(changes.len().max(1));
    let mean = changes.iter().sum::<f32>() / count;
    let spread = changes
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f32>()
        / count;
    let scale = if spread > 1e-9 {
        spread.sqrt().recip()
    } else {
        0.0
    };
    for value in &mut changes {
        *value = (*value - mean) * scale;
    }
    changes
}

impl SoundPrint {
    pub fn of(samples: &[f32]) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        let taper: Vec<_> = (0..WINDOW)
            .map(|index| (std::f32::consts::PI * real(index) / real(WINDOW)).sin())
            .collect();
        let edges = band_edges();
        let mut energy = vec![Vec::new(); BANDS];
        for start in (0..samples.len().saturating_sub(WINDOW)).step_by(usize::from(HOP)) {
            let window = samples[start..start + WINDOW].iter().zip(&taper);
            let bins = spectrum(
                fft.as_ref(),
                window.map(|(value, taper)| usable(*value) * taper),
            );
            for (band, edge) in energy.iter_mut().zip(edges.windows(2)) {
                band.push(bins[edge[0]..edge[1]].iter().map(Complex::norm_sqr).sum());
            }
        }
        Self {
            bands: energy.iter().map(|band| changes(band)).collect(),
        }
    }

    fn len(&self) -> usize {
        self.bands[0].len()
    }

    fn spectra(&self, fft: &Arc<dyn Fft<f32>>) -> impl Iterator<Item = Vec<Complex<f32>>> {
        self.bands
            .iter()
            .map(|band| spectrum(fft.as_ref(), band.iter().copied()))
    }

    fn likeness(&self, other: &Self) -> Vec<f32> {
        let (own, others) = (self.len(), other.len());
        let size = (own + others).next_power_of_two();
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(size);
        let mut total = vec![Complex::default(); size];
        for (left, right) in self.spectra(&fft).zip(other.spectra(&fft)) {
            for (sum, (left, right)) in total.iter_mut().zip(left.iter().zip(&right)) {
                *sum += left * right.conj();
            }
        }
        planner.plan_fft_inverse(size).process(&mut total);
        (0..(own + others).saturating_sub(1))
            .map(|index| {
                let shared = (index + 1)
                    .min(own + others - 1 - index)
                    .min(own)
                    .min(others);
                if shared < MIN_OVERLAP {
                    return 0.0;
                }
                total[(size + index + 1 - others) % size].re / real(shared).sqrt()
            })
            .collect()
    }

    fn match_with(&self, other: &Self) -> Option<Match> {
        let likeness = self.likeness(other);
        let (peak, height) = likeness
            .iter()
            .copied()
            .enumerate()
            .max_by(|left, right| left.1.total_cmp(&right.1))?;
        let far = |(index, value): (usize, &f32)| {
            (index.abs_diff(peak) > PEAK_WIDTH && *value != 0.0).then_some(*value)
        };
        let (mut squares, mut count, mut second) = (0.0, 0_usize, 0.0_f32);
        for value in likeness.iter().enumerate().filter_map(far) {
            squares += value * value;
            count += 1;
            second = second.max(value);
        }
        let strength = height / (squares / real(count.max(1))).sqrt().max(f32::EPSILON);
        if height <= 0.0 || strength < MIN_STRENGTH || height < second * MIN_LEAD {
            return None;
        }
        let around = |index: Option<usize>| index.and_then(|index| likeness.get(index));
        let before = around(peak.checked_sub(1)).copied().unwrap_or_default();
        let after = around(Some(peak + 1)).copied().unwrap_or_default();
        let bend = before - 2.0 * height + after;
        let nudge = if bend < 0.0 {
            (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "hop counts stay far below the f64 integer limit"
        )]
        let hops = (peak + 1) as f64 - other.len() as f64 + f64::from(nudge);
        Some(Match { hops, strength })
    }
}

pub fn offsets(prints: &[SoundPrint]) -> Result<Vec<TimeCode>, usize> {
    let mut found: Vec<Option<f64>> = vec![None; prints.len()];
    if let Some(first) = found.first_mut() {
        *first = Some(0.0);
    }
    let mut pairs = Vec::new();
    for (left, print) in prints.iter().enumerate() {
        for (right, other) in prints.iter().enumerate().skip(left + 1) {
            if let Some(found) = print.match_with(other) {
                pairs.push((left, right, found));
            }
        }
    }
    pairs.sort_by(|left, right| right.2.strength.total_cmp(&left.2.strength));
    while found.contains(&None) {
        let next =
            pairs.iter().find_map(
                |(left, right, matched)| match (found[*left], found[*right]) {
                    (Some(known), None) => Some((*right, known + matched.hops)),
                    (None, Some(known)) => Some((*left, known - matched.hops)),
                    _ => None,
                },
            );
        let (index, at) = next.ok_or_else(|| loneliest(prints.len(), &pairs))?;
        found[index] = Some(at);
    }
    Ok(found.into_iter().flatten().map(time_of).collect())
}

fn loneliest(recordings: usize, pairs: &[(usize, usize, Match)]) -> usize {
    let matches = |index: &usize| {
        let has = |(left, right, _): &&(usize, usize, Match)| left == index || right == index;
        pairs.iter().filter(has).count()
    };
    (0..recordings).min_by_key(matches).unwrap_or_default()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "recordings stay far below the limits of a time code"
)]
fn time_of(hops: f64) -> TimeCode {
    let ticks = TICKS_PER_SECOND / i64::from(SYNC_RATE) * i64::from(HOP);
    TimeCode::from_ticks((hops * ticks as f64).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = SYNC_RATE as usize;

    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            real(usize::from(u16::try_from(self.0 >> 48).unwrap())) / 32_768.0 - 1.0
        }
    }

    fn scene(seed: u64, seconds: usize) -> Vec<f32> {
        let mut dice = Dice(seed);
        let mut samples = Vec::with_capacity(seconds * SECOND);
        let mut smooth = 0.0;
        while samples.len() < seconds * SECOND {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a made-up length is a small positive number"
            )]
            let length = 1500 + (dice.next().abs() * 3000.0) as usize;
            let loudness = dice.next().max(0.0) * 0.5;
            let color = 0.1 + dice.next().abs() * 0.8;
            for index in 0..length {
                smooth += (dice.next() - smooth) * color;
                let shape = (std::f32::consts::PI * real(index) / real(length)).sin();
                samples.push(smooth * loudness * shape);
            }
        }
        samples.truncate(seconds * SECOND);
        samples
    }

    fn heard(scene: &[f32], from: usize, to: usize, gain: f32, noise: f32, seed: u64) -> Vec<f32> {
        let mut dice = Dice(seed);
        let mut muffled = 0.0;
        (from..to)
            .map(|index| {
                let echo = index.checked_sub(900).map_or(0.0, |early| scene[early]);
                muffled += (scene[index] + echo * 0.4 - muffled) * 0.6;
                (muffled * gain + dice.next() * noise).clamp(-1.0, 1.0)
            })
            .collect()
    }

    fn prints(recordings: &[Vec<f32>]) -> Vec<SoundPrint> {
        recordings
            .iter()
            .map(|samples| SoundPrint::of(samples))
            .collect()
    }

    fn assert_near(found: TimeCode, samples: i64) {
        let expected = TimeCode::from_ticks(samples * (TICKS_PER_SECOND / i64::from(SYNC_RATE)));
        let error = (found - expected).as_millis().abs();
        assert!(error <= 15, "{error} ms away from {expected:?}");
    }

    #[test]
    fn recordings_of_one_scene_are_aligned_despite_volume_noise_and_start() {
        let scene = scene(11, 60);
        let recordings = [
            heard(&scene, 5 * SECOND, 50 * SECOND, 1.0, 0.002, 1),
            heard(&scene, 12_345, 40 * SECOND, 0.05, 0.004, 2),
            heard(&scene, 20 * SECOND + 777, 60 * SECOND, 3.0, 0.05, 3),
        ];
        let found = offsets(&prints(&recordings)).unwrap();
        assert_eq!(found[0], TimeCode::ZERO);
        assert_near(found[1], 12_345 - 80_000);
        assert_near(found[2], 15 * 16_000 + 777);
    }

    #[test]
    fn cameras_that_never_overlap_are_joined_by_a_longer_recording() {
        let scene = scene(5, 60);
        let recordings = [
            heard(&scene, 0, 20 * SECOND, 1.0, 0.01, 1),
            heard(&scene, 35 * SECOND, 60 * SECOND, 0.5, 0.01, 2),
            heard(&scene, 0, 60 * SECOND, 0.8, 0.01, 3),
        ];
        let found = offsets(&prints(&recordings)).unwrap();
        assert_near(found[1], 35 * 16_000);
        assert_near(found[2], 0);
    }

    #[test]
    fn the_recording_that_does_not_belong_is_named() {
        let (scene, other) = (scene(3, 30), scene(4, 30));
        let far = heard(&scene, SECOND, 30 * SECOND, 0.4, 0.01, 2);
        assert_eq!(offsets(&prints(&[other, scene, far])), Err(0));
    }

    #[test]
    fn unrelated_silent_or_too_short_recordings_are_refused() {
        let known = scene(7, 40);
        for other in [
            scene(8, 40),
            scene(9, 90),
            vec![0.0; 40 * SECOND],
            vec![0.0; 100],
            known[..SECOND].to_vec(),
        ] {
            assert!(offsets(&prints(&[known.clone(), other])).is_err());
        }
    }

    #[test]
    fn the_same_beat_in_different_places_is_not_a_match() {
        let beat = |seed| {
            let voice = scene(seed, 40);
            let mut dice = Dice(99);
            let click: Vec<_> = (0..800).map(|_| dice.next()).collect();
            let sample = |(index, value): (usize, &f32)| {
                value * 0.3 + click.get(index % (SECOND / 2)).copied().unwrap_or(0.0) * 0.5
            };
            voice.iter().enumerate().map(sample).collect::<Vec<_>>()
        };
        assert!(offsets(&prints(&[beat(21), beat(22)])).is_err());
    }

    #[test]
    fn a_broken_sample_neither_makes_a_match_nor_spoils_one() {
        let known = scene(7, 40);
        for broken in [f32::NAN, f32::INFINITY, f32::MAX] {
            let mut other = scene(8, 40);
            other[20 * SECOND] = broken;
            assert!(
                offsets(&prints(&[known.clone(), other])).is_err(),
                "{broken}"
            );
            let mut same = heard(&known, 5 * SECOND, 40 * SECOND, 0.5, 0.01, 1);
            same[20 * SECOND] = broken;
            let found = offsets(&prints(&[known.clone(), same])).unwrap();
            assert_near(found[1], 5 * 16_000);
        }
    }
}
