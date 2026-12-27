use domain::{CancelFlag, TimeCode};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

pub const BEAT_RATE: u32 = 16_000;
pub const LONGEST_MUSIC: TimeCode = TimeCode::from_millis(30 * 60 * 1000);
const WINDOW: usize = 1024;
const HOP: usize = 160;
const HOPS_PER_SECOND: usize = BEAT_RATE as usize / HOP;
const HOP_LENGTH: TimeCode = TimeCode::from_millis(10);
const ONSET_LEAD: usize = 6;
const SHORTEST: usize = 4 * HOPS_PER_SECOND;
const LONGEST: usize = 30 * 60 * HOPS_PER_SECOND;
const BANDS: usize = 16;
const LOWEST_BIN: f32 = 3.0;
const HIGHEST_BIN: f32 = 400.0;
const FLOOR: f32 = 1e-3;
const COMMON_FLOOR: f32 = 1e-5;
const QUIET: f32 = 1e-6;
const LOCAL_MEAN: usize = HOPS_PER_SECOND / 2;
const SLOWEST: f32 = 60.0;
const FASTEST: f32 = 200.0;
const USUAL: f32 = 120.0;
const TEMPO_STEP: f32 = 1.002;
const REPEATS: usize = 4;
const LONG_REPEATS: usize = 16;
const CLEAR_PULSE: f32 = 0.1;
const STEADINESS: f32 = 100.0;
const FAINT: f32 = 0.2;
const CANCEL_EVERY: usize = 1024;

#[expect(
    clippy::cast_precision_loss,
    reason = "hop counts stay far below the f32 integer limit"
)]
const fn real(value: usize) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "positions are positive and shorter than the longest music"
)]
fn whole(value: f32) -> usize {
    value.max(0.0).round() as usize
}

fn band_edges() -> [usize; BANDS + 1] {
    std::array::from_fn(|index| {
        let position = real(index) / real(BANDS);
        whole(LOWEST_BIN * (HIGHEST_BIN / LOWEST_BIN).powf(position)) + index
    })
}

const fn usable(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn energies(samples: &[f32], cancel: &CancelFlag) -> Option<Vec<Vec<f32>>> {
    let fft = FftPlanner::new().plan_fft_forward(WINDOW);
    let taper: Vec<_> = (0..WINDOW)
        .map(|index| (std::f32::consts::PI * real(index) / real(WINDOW)).sin())
        .collect();
    let edges = band_edges();
    let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
    let mut bins = vec![Complex::default(); WINDOW];
    let mut bands = vec![Vec::new(); BANDS];
    let windows = samples.windows(WINDOW).step_by(HOP).take(LONGEST);
    for (number, window) in windows.enumerate() {
        if number % CANCEL_EVERY == 0 && cancel.is_cancelled() {
            return None;
        }
        for (bin, (value, taper)) in bins.iter_mut().zip(window.iter().zip(&taper)) {
            *bin = Complex::new(usable(*value) * taper, 0.0);
        }
        fft.process_with_scratch(&mut bins, &mut scratch);
        for (band, edge) in bands.iter_mut().zip(edges.windows(2)) {
            band.push(bins[edge[0]..edge[1]].iter().map(Complex::norm_sqr).sum());
        }
    }
    Some(bands)
}

fn onsets(bands: &[Vec<f32>]) -> Vec<f32> {
    let count = bands.first().map_or(0, Vec::len).saturating_sub(1);
    let mut rises = vec![0.0; count];
    let loudest = |band: &Vec<f32>| band.iter().copied().fold(0.0, f32::max);
    let common = bands.iter().map(loudest).fold(0.0, f32::max) * COMMON_FLOOR;
    for band in bands {
        let floor = (loudest(band) * FLOOR).max(common);
        if floor < QUIET {
            continue;
        }
        for (rise, pair) in rises.iter_mut().zip(band.windows(2)) {
            *rise += ((pair[1] + floor) / (pair[0] + floor)).ln().max(0.0);
        }
    }
    let mut sum: f64 = rises.iter().take(LOCAL_MEAN).copied().map(f64::from).sum();
    let mut size = LOCAL_MEAN.min(count);
    let mut centered = Vec::with_capacity(count);
    for (index, rise) in rises.iter().enumerate() {
        if let Some(next) = rises.get(index + LOCAL_MEAN) {
            sum += f64::from(*next);
            size += 1;
        }
        if index > LOCAL_MEAN {
            sum -= f64::from(rises[index - LOCAL_MEAN - 1]);
            size -= 1;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "an average of small numbers fits"
        )]
        let mean = sum as f32 / real(size.max(1));
        centered.push(rise - mean);
    }
    let smooth = |index: usize| {
        let near = |index: usize| centered.get(index).copied().unwrap_or_default();
        let before = index.checked_sub(1).map_or(0.0, near);
        before.mul_add(0.25, near(index).mul_add(0.5, near(index + 1) * 0.25))
    };
    let smoothed: Vec<_> = (0..count).map(smooth).collect();
    let power = smoothed.iter().map(|value| value * value).sum::<f32>() / real(count.max(1));
    if power < QUIET {
        return Vec::new();
    }
    let scale = power.sqrt().recip();
    smoothed.iter().map(|value| value * scale).collect()
}

fn repetition(onsets: &[f32], longest: usize) -> Vec<f32> {
    (0..=longest)
        .map(|lag| {
            let later = onsets.get(lag..).unwrap_or_default();
            let shared = later.len().max(1);
            later.iter().zip(onsets).map(|(a, b)| a * b).sum::<f32>() / real(shared)
        })
        .collect()
}

fn pulse(repetition: &[f32], period: f32, repeats: usize) -> f32 {
    let at = |position: f32| {
        let index = whole(position.floor());
        let part = position.fract();
        match repetition.get(index..index + 2) {
            Some([left, right]) => right.mul_add(part, left * (1.0 - part)),
            _ => 0.0,
        }
    };
    let total: f32 = (1..=repeats).map(|times| at(period * real(times))).sum();
    total / real(repeats)
}

fn period(onsets: &[f32]) -> Option<f32> {
    let hops = |tempo: f32| real(HOPS_PER_SECOND) * 60.0 / tempo;
    let longest = whole(hops(SLOWEST)) * LONG_REPEATS + 2;
    let repetition = repetition(onsets, longest.min(onsets.len() / 2));
    let tempos = std::iter::successors(Some(SLOWEST), |tempo| Some(tempo * TEMPO_STEP));
    let best = tempos
        .take_while(|tempo| *tempo <= FASTEST)
        .map(|tempo| {
            let distance = (tempo / USUAL).log2();
            let likely = (-0.5 * distance * distance).exp();
            (
                hops(tempo),
                pulse(&repetition, hops(tempo), REPEATS) * likely,
            )
        })
        .max_by(|left, right| left.1.total_cmp(&right.1))?
        .0;
    if pulse(&repetition, best, REPEATS) < CLEAR_PULSE {
        return None;
    }
    let repeats = LONG_REPEATS.min(whole(real(repetition.len()) / best).saturating_sub(1));
    let repeats = repeats.max(REPEATS);
    (-20_i16..=20)
        .map(|step| best * f32::from(step).mul_add(0.001, 1.0))
        .max_by(|left, right| {
            let strength = |period: &f32| pulse(&repetition, *period, repeats);
            strength(left).total_cmp(&strength(right))
        })
}

fn followed(onsets: &[f32], period: f32, cancel: &CancelFlag) -> Option<Vec<usize>> {
    let (nearest, farthest) = (whole(period * 0.5).max(1), whole(period * 2.0));
    let penalties: Vec<_> = (nearest..=farthest)
        .map(|gap| STEADINESS * (real(gap) / period).ln().powi(2))
        .collect();
    let mut scores: Vec<f32> = Vec::with_capacity(onsets.len());
    let mut origins: Vec<Option<usize>> = Vec::with_capacity(onsets.len());
    for (index, onset) in onsets.iter().enumerate() {
        if index % CANCEL_EVERY == 0 && cancel.is_cancelled() {
            return None;
        }
        let best = penalties
            .iter()
            .zip(nearest..)
            .filter_map(|(penalty, gap)| {
                let origin = index.checked_sub(gap)?;
                Some((origin, scores[origin] - penalty))
            })
            .max_by(|left, right| left.1.total_cmp(&right.1))
            .filter(|(_, score)| *score > 0.0);
        scores.push(onset + best.map_or(0.0, |(_, score)| score));
        origins.push(best.map(|(origin, _)| origin));
    }
    let tail = onsets.len().saturating_sub(whole(period));
    let last = (tail..onsets.len()).max_by(|left, right| scores[*left].total_cmp(&scores[*right]));
    let mut found: Vec<_> = std::iter::successors(last, |index| origins[*index]).collect();
    found.reverse();
    Some(found)
}

fn without_faint_ends(beats: &[usize], onsets: &[f32]) -> Vec<usize> {
    let strength = |beat: &usize| {
        let near = beat.saturating_sub(3)..(beat + 4).min(onsets.len());
        onsets[near].iter().copied().fold(0.0, f32::max)
    };
    let usual = beats.iter().map(strength).sum::<f32>() / real(beats.len().max(1));
    let is_clear = |beat: &usize| strength(beat) >= usual * FAINT;
    let first = beats.iter().position(is_clear);
    let last = beats.iter().rposition(is_clear);
    first
        .zip(last)
        .map_or_else(Vec::new, |(first, last)| beats[first..=last].to_vec())
}

fn time_of_hop(hop: usize) -> TimeCode {
    let hop = i64::try_from(hop).unwrap_or(i64::MAX);
    TimeCode::from_ticks(HOP_LENGTH.ticks().saturating_mul(hop))
}

pub fn beats(samples: &[f32], cancel: &CancelFlag) -> Option<Vec<TimeCode>> {
    let onsets = onsets(&energies(samples, cancel)?);
    if onsets.len() < SHORTEST {
        return Some(Vec::new());
    }
    let Some(period) = period(&onsets) else {
        return Some(Vec::new());
    };
    let followed = followed(&onsets, period, cancel)?;
    let clear = without_faint_ends(&followed, &onsets);
    Some(
        clear
            .into_iter()
            .map(|hop| time_of_hop(hop + ONSET_LEAD))
            .collect(),
    )
}

#[cfg(test)]
mod tests;
