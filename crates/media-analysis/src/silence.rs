use crate::SAMPLE_RATE;
use domain::{Span, TimeCode, TimeRange};

const WINDOW_MS: usize = 20;
const SHORTEST: TimeCode = TimeCode::from_millis(400);
const FLOOR: f32 = 0.003;

#[expect(
    clippy::cast_precision_loss,
    reason = "a window holds a few hundred samples"
)]
fn level(window: &[f32]) -> f32 {
    (window.iter().map(|value| value * value).sum::<f32>() / window.len() as f32).sqrt()
}

pub fn silences(samples: &[f32]) -> Vec<Span> {
    pauses(samples, SHORTEST)
}

pub fn pauses(samples: &[f32], shortest: TimeCode) -> Vec<Span> {
    let levels: Vec<f32> = samples
        .chunks(SAMPLE_RATE as usize * WINDOW_MS / 1000)
        .map(level)
        .collect();
    let mut sorted = levels.clone();
    sorted.sort_unstable_by(f32::total_cmp);
    let speech = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0);
    let threshold = (speech * 0.06).max(FLOOR);
    let time = |window: usize| {
        TimeCode::from_millis(i64::try_from(window * WINDOW_MS).unwrap_or(i64::MAX))
    };
    let mut result = Vec::new();
    let mut start = None;
    for (window, level) in levels.iter().copied().chain([f32::MAX]).enumerate() {
        match (start, level < threshold) {
            (None, true) => start = Some(window),
            (Some(first), false) => {
                start = None;
                if let Ok(range) = TimeRange::new(time(first), time(window))
                    && range.duration() >= shortest
                {
                    result.push(Span(range));
                }
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(millis: usize, level: f32) -> impl Iterator<Item = f32> {
        (0..millis * 16).map(move |index| if index % 40 < 20 { level } else { -level })
    }

    #[test]
    fn finds_pauses_but_not_short_gaps() {
        let samples: Vec<f32> = tone(1000, 0.3)
            .chain(tone(800, 0.001))
            .chain(tone(1000, 0.3))
            .chain(tone(200, 0.0))
            .chain(tone(500, 0.3))
            .chain(tone(600, 0.0))
            .collect();
        let found: Vec<_> = silences(&samples)
            .iter()
            .map(|span| (span.0.start().as_millis(), span.0.end().as_millis()))
            .collect();
        assert_eq!(found, [(1000, 1800), (3500, 4100)]);
    }

    #[test]
    fn nothing_is_found_without_sound() {
        assert!(silences(&[]).is_empty());
    }
}
