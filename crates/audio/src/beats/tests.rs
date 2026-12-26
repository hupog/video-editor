use super::*;

const SECOND: usize = BEAT_RATE as usize;

fn noise(seconds: usize, level: f32) -> Vec<f32> {
    let mut state = 77_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        level * (real(usize::from(state.to_le_bytes()[3])) / 127.5 - 1.0)
    };
    (0..seconds * SECOND).map(|_| next()).collect()
}

fn drums(tempo: usize, seconds: usize) -> Vec<f32> {
    let mut samples = noise(seconds, 0.002);
    let spacing = 60 * SECOND / tempo;
    for (number, start) in (0..samples.len()).step_by(spacing).enumerate() {
        let tone = if number % 2 == 0 { 60.0 } else { 900.0 };
        for (index, sample) in samples.iter_mut().skip(start).take(2000).enumerate() {
            let time = real(index) / real(SECOND);
            *sample += 0.6 * (std::f32::consts::TAU * tone * time).sin() * (-time * 25.0).exp();
        }
    }
    samples
}

fn heard(samples: &[f32]) -> Vec<TimeCode> {
    beats(samples, &CancelFlag::default()).unwrap()
}

#[test]
fn every_beat_is_found_within_twelve_milliseconds() {
    for tempo in [75, 96, 120, 125, 150] {
        let found = heard(&drums(tempo, 30));
        let expected = tempo / 2;
        assert!(
            found.len().abs_diff(expected) <= 1,
            "{tempo}: {}",
            found.len()
        );
        let spacing = 60_000 / i64::try_from(tempo).unwrap();
        for beat in &found {
            let after = beat.as_millis() % spacing;
            let distance = after.min(spacing - after);
            assert!(
                distance <= 12,
                "{tempo}: {} is {distance} away",
                beat.as_millis()
            );
        }
    }
}

#[test]
fn silence_noise_and_broken_or_short_sound_have_no_beat() {
    let hum: Vec<_> = (0..20 * SECOND)
        .map(|index| 0.3 * (std::f32::consts::TAU * 50.0 * real(index) / real(SECOND)).sin())
        .collect();
    for samples in [
        Vec::new(),
        vec![0.5; 100],
        vec![0.0; 20 * SECOND],
        vec![f32::NAN; 20 * SECOND],
        vec![f32::INFINITY; 20 * SECOND],
        noise(60, 0.3),
        drums(120, 3),
        hum,
    ] {
        assert_eq!(heard(&samples), []);
    }
}

#[test]
fn silent_ends_have_no_beats() {
    let mut samples = vec![0.0; 6 * SECOND];
    samples.extend(drums(120, 20));
    samples.extend(vec![0.0; 6 * SECOND]);
    let found = heard(&samples);
    assert!(found.first().is_some_and(|beat| beat.as_millis() >= 5900));
    assert!(found.last().is_some_and(|beat| beat.as_millis() <= 26_100));
}

#[test]
fn a_cancelled_search_stops() {
    let cancel = CancelFlag::default();
    cancel.cancel();
    assert_eq!(beats(&drums(120, 10), &cancel), None);
}
