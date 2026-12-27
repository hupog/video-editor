use super::*;
use domain::{Band, Compressor, DeEsser, Gate, Reverb};

const SECOND: usize = 48_000;

#[expect(
    clippy::cast_precision_loss,
    reason = "synthetic tones need no exact phase"
)]
fn tone(hz: f32, peak_db: f32, frames: usize) -> Vec<[f32; 2]> {
    let step = f64::from(hz) * std::f64::consts::TAU / 48_000.0;
    let peak = f64::from(level(peak_db));
    (0..frames)
        .map(|index| {
            #[expect(clippy::cast_possible_truncation, reason = "samples are f32")]
            let value = ((index as f64 * step).sin() * peak) as f32;
            [value; 2]
        })
        .collect()
}

fn noise(frames: usize, mut seed: u32) -> Vec<[f32; 2]> {
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f32::from(u16::try_from(seed >> 16).unwrap()) / 32_768.0 - 1.0
    };
    (0..frames).map(|_| [next() * 0.4, next() * 0.4]).collect()
}

fn level(gain_db: f32) -> f32 {
    crate::level(gain_db)
}

#[expect(clippy::cast_precision_loss, reason = "tests last a few seconds")]
fn power_db(samples: &[[f32; 2]], side: usize) -> f32 {
    let energy: f64 = samples
        .iter()
        .map(|frame| f64::from(frame[side]).powi(2))
        .sum();
    #[expect(clippy::cast_possible_truncation, reason = "decibels are small")]
    let power = (10.0 * (energy / samples.len() as f64).max(1e-30).log10()) as f32;
    power
}

fn through(effects: &SoundEffects, input: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut samples = input.to_vec();
    SoundRack::of(effects).unwrap().process(&mut samples);
    samples
}

fn change_db(effects: &SoundEffects, input: &[[f32; 2]]) -> f32 {
    let output = through(effects, input);
    let settled = input.len() / 2;
    power_db(&output[settled..], 0) - power_db(&input[settled..], 0)
}

fn near(value: f32, wanted: f32, margin: f32) {
    assert!((value - wanted).abs() <= margin, "{value}, not {wanted}");
}

const FLAT: Band = Band {
    hz: 1000.0,
    gain_db: 0.0,
    sharpness: 1.0,
};

fn equalized(low_cut_hz: f32, high_cut_hz: f32, band: Band) -> SoundEffects {
    SoundEffects {
        equalizer: Some(Equalizer {
            low_cut_hz,
            high_cut_hz,
            bands: [band, FLAT, FLAT],
        }),
        ..SoundEffects::default()
    }
}

fn gated(threshold_db: f32) -> SoundEffects {
    SoundEffects {
        gate: Some(Gate {
            threshold_db,
            release_ms: 100.0,
        }),
        ..SoundEffects::default()
    }
}

fn compressed(threshold_db: f32, ratio: f32, makeup_db: f32) -> SoundEffects {
    SoundEffects {
        compressor: Some(Compressor {
            threshold_db,
            ratio,
            attack_ms: 5.0,
            release_ms: 100.0,
            makeup_db,
        }),
        ..SoundEffects::default()
    }
}

fn echoing(seconds: f32, amount: f32) -> SoundEffects {
    SoundEffects {
        reverb: Some(Reverb { seconds, amount }),
        ..SoundEffects::default()
    }
}

pub(super) fn everything() -> SoundEffects {
    SoundEffects {
        gate: gated(-50.0).gate,
        equalizer: equalized(
            90.0,
            16_000.0,
            Band {
                hz: 3000.0,
                gain_db: 4.0,
                sharpness: 1.0,
            },
        )
        .equalizer,
        de_esser: Some(DeEsser {
            hz: 6500.0,
            reduction_db: 8.0,
        }),
        compressor: compressed(-20.0, 3.0, 4.0).compressor,
        reverb: echoing(1.2, 0.3).reverb,
        pan: 0.25,
    }
}

#[test]
fn a_band_changes_its_frequency_and_leaves_the_far_ones() {
    let boosted = equalized(
        Equalizer::NO_LOW_CUT,
        Equalizer::NO_HIGH_CUT,
        Band {
            hz: 1000.0,
            gain_db: 9.0,
            sharpness: 2.0,
        },
    );
    for (hz, change, margin) in [
        (60.0, 0.0, 0.1),
        (1000.0, 9.0, 0.1),
        (1400.0, 3.22, 0.1),
        (12_000.0, 0.0, 0.1),
    ] {
        let measured = change_db(&boosted, &tone(hz, -12.0, SECOND));
        println!("{hz} Hz: {measured:.2} dB");
        near(measured, change, margin);
    }
}

#[test]
fn a_telephone_only_lets_the_middle_through() {
    let phone = equalized(300.0, 3400.0, FLAT);
    for (hz, least, most) in [
        (50.0, -90.0, -50.0),
        (150.0, -26.0, -22.0),
        (300.0, -3.3, -2.7),
        (1000.0, -0.1, 0.1),
        (3400.0, -3.3, -2.7),
        (10_000.0, -90.0, -36.0),
    ] {
        let measured = change_db(&phone, &tone(hz, -12.0, SECOND));
        println!("{hz} Hz: {measured:.2} dB");
        assert!((least..=most).contains(&measured), "{hz} Hz: {measured}");
    }
}

#[test]
fn the_compressor_reduces_known_levels_by_its_ratio() {
    let effects = compressed(-30.0, 4.0, 0.0);
    for (input, output) in [(-50.0, -50.0), (-22.0, -28.0), (-10.0, -25.0), (0.0, -22.5)] {
        let change = change_db(&effects, &tone(1000.0, input, SECOND));
        println!("{input} dB comes out at {:.2} dB", input + change);
        near(input + change, output, 0.4);
    }
    let louder = change_db(&compressed(-30.0, 4.0, 10.0), &tone(1000.0, -10.0, SECOND));
    near(louder, -5.0, 0.4);
}

#[test]
fn the_gate_closes_on_noise_and_opens_for_the_voice() {
    let mut input = tone(400.0, -55.0, SECOND);
    input.extend(tone(400.0, -12.0, SECOND));
    input.extend(tone(400.0, -55.0, SECOND));
    let output = through(&gated(-40.0), &input);
    let loud = |samples: &[[f32; 2]]| samples.iter().copied().map(loudest).fold(0.0, f32::max);
    assert!(loud(&output[..SECOND]) <= 0.0);
    near(power_db(&output[SECOND + 4800..2 * SECOND], 0), -15.0, 0.1);
    assert!(loud(&output[2 * SECOND + 1000..2 * SECOND + 2000]) > 0.001);
    assert!(loud(&output[2 * SECOND + SECOND / 2..]) <= 0.0);
}

#[test]
fn only_the_hiss_of_an_s_is_lowered_at_any_level() {
    let effects = SoundEffects {
        de_esser: Some(DeEsser {
            hz: 6500.0,
            reduction_db: 12.0,
        }),
        ..SoundEffects::default()
    };
    for level in [-6.0, -36.0] {
        near(
            change_db(&effects, &tone(6500.0, level, SECOND)),
            -12.0,
            0.3,
        );
        near(change_db(&effects, &tone(300.0, level, SECOND)), 0.0, 0.05);
        near(change_db(&effects, &tone(1500.0, level, SECOND)), 0.0, 0.3);
    }
}

#[test]
fn a_reverberation_fades_sixty_decibels_in_its_time() {
    for seconds in [0.5_f32, 1.5, 3.0] {
        let burst = 4800;
        let mut input = vec![[0.0; 2]; burst + frames_of(seconds * 1000.0) + SECOND];
        input[..burst].copy_from_slice(&tone(400.0, -6.0, burst));
        let output = through(&echoing(seconds, 1.0), &input);
        let around = |share: f32| {
            let at = burst + 4000 + frames_of(seconds * share * 1000.0);
            power_db(&output[at..at + 4800], 0)
        };
        let fallen = around(0.0) - around(0.5);
        println!("{seconds} s falls {fallen:.1} dB in half its time");
        near(fallen, 30.0, 5.0);
    }
    let dry: Vec<_> = noise(2 * SECOND, 7)
        .into_iter()
        .map(|frame| [frame[0]; 2])
        .collect();
    let change = change_db(&echoing(1.5, 1.0), &dry);
    println!("only the room is {change:.1} dB away from the voice");
    near(change, 0.0, 4.0);
}

#[test]
fn the_balance_lowers_only_the_far_side() {
    let input = tone(500.0, -12.0, SECOND);
    let sides = |pan| {
        let effects = SoundEffects {
            pan,
            ..SoundEffects::default()
        };
        let output = through(&effects, &input);
        [0, 1].map(|side| power_db(&output, side) - power_db(&input, side))
    };
    let [left, right] = sides(-0.5);
    near(left, 0.0, 0.01);
    near(right, -3.01, 0.05);
    let [left, right] = sides(1.0);
    assert!(left < -200.0);
    near(right, 0.0, 0.01);
    assert!(SoundRack::of(&SoundEffects::default()).is_none());
}

#[test]
fn silence_stays_silent_and_everything_ends_in_silence() {
    let quiet = through(&everything(), &vec![[0.0; 2]; SECOND]);
    assert!(quiet.iter().flatten().all(|value| value.abs() <= 0.0));
    let mut input = noise(SECOND / 2, 3);
    input.resize(12 * SECOND, [0.0; 2]);
    let output = through(&everything(), &input);
    let last = &output[11 * SECOND..];
    assert!(last.iter().flatten().all(|value| value.abs() <= 0.0));
    let tail = SECOND / 2 + SoundRack::tail(&everything());
    assert!(power_db(&output[tail..tail + 4800], 0) < -70.0);
}

#[test]
fn blocks_of_any_size_give_the_same_samples() {
    let input = noise(2 * SECOND, 11);
    let whole = through(&everything(), &input);
    for size in [1, 64, 777, 12_000] {
        let mut rack = SoundRack::of(&everything()).unwrap();
        let mut pieces = input.clone();
        pieces.chunks_mut(size).for_each(|part| rack.process(part));
        let same = whole.as_flattened().iter().zip(pieces.as_flattened());
        assert!(same.into_iter().all(|(a, b)| a.to_bits() == b.to_bits()));
    }
}

#[test]
fn a_later_start_that_settled_sounds_the_same() {
    let mut input = Vec::new();
    for part in 0..40 {
        let mut piece = noise(SECOND / 5, part);
        if part % 3 == 0 {
            piece.fill([0.001; 2]);
        }
        input.extend(piece);
    }
    let effects = everything();
    let whole = through(&effects, &input);
    let start = 6 * SECOND;
    let from = start - SoundRack::settling(&effects);
    let late = through(&effects, &input[from..]);
    let (whole, late) = (&whole[start..], &late[start - from..]);
    let difference: Vec<_> = whole
        .iter()
        .zip(late)
        .map(|(a, b)| [a[0] - b[0], a[1] - b[1]])
        .collect();
    let difference = power_db(&difference, 0) - power_db(whole, 0);
    println!("a seek differs by {difference:.1} dB");
    assert!(difference < -50.0, "{difference} dB");
}

#[test]
fn broken_samples_never_stay_inside() {
    let mut input = tone(300.0, -12.0, SECOND);
    input[100] = [f32::NAN, f32::INFINITY];
    input[200] = [f32::MAX, f32::MIN];
    let output = through(&everything(), &input);
    assert!(output.iter().flatten().all(|value| value.is_finite()));
    let last = SECOND - 4800;
    assert!(power_db(&output[last..], 0) > -40.0);
}

#[test]
#[ignore = "measures time"]
fn the_cost_of_every_effect() {
    let input = noise(60 * SECOND, 5);
    let one = |name: &str, effects: SoundEffects| {
        let mut samples = input.clone();
        let mut rack = SoundRack::of(&effects).unwrap();
        let started = std::time::Instant::now();
        samples
            .chunks_mut(12_000)
            .for_each(|part| rack.process(part));
        let took = started.elapsed().as_secs_f64();
        println!("{name}: {:.3} % of real time", took / 60.0 * 100.0);
    };
    let all = everything();
    let none = SoundEffects::default();
    one(
        "gate",
        SoundEffects {
            gate: all.gate,
            ..none
        },
    );
    one(
        "equalizer",
        SoundEffects {
            equalizer: all.equalizer,
            ..none
        },
    );
    one(
        "de-esser",
        SoundEffects {
            de_esser: all.de_esser,
            ..none
        },
    );
    one(
        "compressor",
        SoundEffects {
            compressor: all.compressor,
            ..none
        },
    );
    one(
        "reverb",
        SoundEffects {
            reverb: all.reverb,
            ..none
        },
    );
    one("everything", all);
}
