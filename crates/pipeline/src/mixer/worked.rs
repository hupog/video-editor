use super::tests::{Studio, assert_identical, clip, difference_db, everything_heard, recorded};
use super::*;
use crate::exporter::common::ms;
use audio::{LEVEL_WINDOW, SoundRack, time_of};
use domain::{
    Animated, Band, Clip, ClipId, Compressor, DeEsser, Direction, Easing, EditCommand, Equalizer,
    Gate, Pace, RatePoint, Reverb, Sound, SoundEffects, Speed, TrackState,
};
use std::path::Path;
use std::time::Instant;

fn all_effects() -> SoundEffects {
    let band = |hz, gain_db| Band {
        hz,
        gain_db,
        sharpness: 1.0,
    };
    SoundEffects {
        gate: Some(Gate {
            threshold_db: -50.0,
            release_ms: 150.0,
        }),
        equalizer: Some(Equalizer {
            low_cut_hz: 90.0,
            high_cut_hz: 15_000.0,
            bands: [band(250.0, -3.0), band(3000.0, 3.0), band(9000.0, 2.0)],
        }),
        de_esser: Some(DeEsser {
            hz: 6500.0,
            reduction_db: 8.0,
        }),
        compressor: Some(Compressor {
            threshold_db: -20.0,
            ratio: 3.0,
            attack_ms: 8.0,
            release_ms: 150.0,
            makeup_db: 4.0,
        }),
        reverb: Some(Reverb {
            seconds: 1.0,
            amount: 0.25,
        }),
        pan: -0.3,
    }
}

fn linear() -> SoundEffects {
    SoundEffects {
        gate: None,
        de_esser: None,
        compressor: None,
        ..all_effects()
    }
}

fn tone(folder: &Path, name: &str, hz: f64, level: f64, seconds: u32) -> Asset {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a tone needs no exact values"
    )]
    let samples: Vec<_> = (0..48_000 * seconds)
        .flat_map(|index| {
            let turn = std::f64::consts::TAU * hz * f64::from(index) / 48_000.0;
            [(turn.sin() * level * 32_767.0) as i16; 2]
        })
        .collect();
    recorded(folder, name, 48_000, 2, &samples)
}

fn talk(folder: &Path, seconds: u32) -> Asset {
    let mut seed = 5_u32;
    let samples: Vec<_> = (0..48_000 * seconds)
        .map(|index| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = i16::from_ne_bytes([0, seed.to_be_bytes()[0]]);
            if index / 4800 % 23 < 9 {
                noise / 3
            } else {
                noise / 500
            }
        })
        .collect();
    recorded(folder, "talk.wav", 48_000, 1, &samples)
}

fn from_block(studio: &Studio, block: usize, metered: bool) -> Vec<SoundBlock> {
    let cancel = CancelFlag::default();
    let scene = Scene {
        timeline: &studio.timeline,
        assets: &studio.assets,
        unreadable: Unreadable::Fail,
        cancel: &cancel,
        metered,
    };
    let mut mixer = Mixer::starting(scene, block);
    std::iter::from_fn(|| mixer.next_measured().unwrap()).collect()
}

fn samples(blocks: Vec<SoundBlock>) -> Vec<[f32; 2]> {
    blocks.into_iter().flat_map(|block| block.samples).collect()
}

fn on_track(effects: SoundEffects) -> TrackState {
    TrackState {
        effects,
        gain_db: -2.0,
        ..TrackState::default()
    }
}

fn worked_studio() -> Studio {
    let (mut studio, assets) =
        Studio::new(|folder| vec![talk(folder, 40), tone(folder, "music.wav", 220.0, 0.3, 40)]);
    let mut voice = clip(&assets[0], 0, 9000, 500, (1, 1));
    voice.sound.effects = all_effects();
    voice.sound.fade_out = ms(300);
    let mut slow = clip(&assets[0], 10_000, 8000, 2000, (1, 2));
    slow.sound.effects = linear();
    let plain = clip(&assets[0], 18_000, 6000, 11_000, (1, 1));
    studio.track(on_track(all_effects()), vec![voice, slow, plain]);
    let mut music = clip(&assets[1], 0, 26_000, 0, (1, 1));
    music.sound.duck_db = 12.0;
    let id = music.id;
    studio.track(on_track(linear()), vec![music]);
    assert!(studio.timeline.clip(id).is_some());
    studio
}

#[test]
fn measuring_the_levels_changes_no_sample() {
    let mut studio = worked_studio();
    for with_effects in [true, false] {
        if !with_effects {
            let clips: Vec<_> = studio
                .timeline
                .clips()
                .map(|(_, clip)| clip.clone())
                .collect();
            for clip in clips {
                let mut sound = clip.sound;
                sound.effects = SoundEffects::default();
                studio.edit(&[EditCommand::SetSound {
                    clip: clip.id,
                    sound,
                }]);
            }
            let tracks: Vec<_> = studio.timeline.tracks().iter().map(|own| own.id).collect();
            for id in tracks {
                let state = TrackState::default();
                studio.edit(&[EditCommand::SetTrackState { id, state }]);
            }
        }
        let plain = samples(from_block(&studio, 0, false));
        assert!(plain.iter().any(|frame| frame[0].abs() > 0.05));
        assert_identical(&plain, &samples(from_block(&studio, 0, true)));
        assert_identical(&plain, &everything_heard(&studio.timeline, &studio.assets));
    }
}

#[test]
fn effects_heard_from_the_middle_sound_like_the_whole() {
    let mut studio = worked_studio();
    let check = |studio: &Studio, what: &str| {
        let whole = samples(from_block(studio, 0, false));
        for block in [3, 37, 70, 80] {
            let late = samples(from_block(studio, block, false));
            let difference = difference_db(&whole[block * SOUND_BLOCK..], &late);
            println!("{what} from block {block}: {difference:.1} dB");
            assert!(difference < -50.0, "{difference} dB from block {block}");
        }
    };
    check(&studio, "loose");
    let everything: Vec<_> = studio.timeline.clips().map(|(_, clip)| clip.id).collect();
    let nested = studio.nest(&everything);
    check(&studio, "nested");
    studio.edit(&[EditCommand::SetSpeed {
        clip: nested.id,
        speed: Speed::new(5, 4).unwrap(),
        ripple: true,
    }]);
    check(&studio, "nested and faster");
}

#[test]
fn nesting_does_not_change_what_the_effects_do() {
    let mut studio = worked_studio();
    let before = everything_heard(&studio.timeline, &studio.assets);
    let everything: Vec<_> = studio.timeline.clips().map(|(_, clip)| clip.id).collect();
    studio.nest(&everything);
    let after = everything_heard(&studio.timeline, &studio.assets);
    let difference = difference_db(&before, &after);
    println!("nested differs by {difference:.1} dB");
    assert!(difference < -90.0, "{difference} dB");
}

fn one_tone(effects: SoundEffects) -> (Studio, ClipId) {
    let (mut studio, assets) = Studio::new(|folder| {
        vec![
            tone(folder, "tone.wav", 440.0, 0.3, 10),
            recorded(folder, "nothing.wav", 48_000, 2, &vec![0; 48_000 * 16]),
        ]
    });
    let mut heard = clip(&assets[0], 1000, 3000, 0, (1, 1));
    heard.sound.effects = effects;
    let id = heard.id;
    studio.track(TrackState::default(), vec![heard]);
    studio.track(
        TrackState::default(),
        vec![clip(&assets[1], 0, 8000, 0, (1, 1))],
    );
    (studio, id)
}

fn power_db(samples: &[[f32; 2]]) -> f64 {
    let values = samples.as_flattened().iter();
    let energy: f64 = values.map(|value| f64::from(*value).powi(2)).sum();
    10.0 * energy.max(1e-30).log10()
}

fn loudest(samples: &[[f32; 2]]) -> f32 {
    let values = samples.as_flattened().iter();
    values.fold(0.0, |found, value| value.abs().max(found))
}

#[test]
fn a_reverberation_starts_with_its_clip_and_rings_after_it() {
    let (studio, _) = one_tone(linear());
    let heard = everything_heard(&studio.timeline, &studio.assets);
    assert_eq!(heard.len(), 8 * 48_000);
    assert!(loudest(&heard[..48_000]) <= 0.0);
    assert!(loudest(&heard[48_001..48_020]) > 0.0);
    let ringing = loudest(&heard[4 * 48_000 + 4800..4 * 48_000 + 9600]);
    let later = loudest(&heard[4 * 48_000 + 40_000..4 * 48_000 + 44_800]);
    println!("after the cut {ringing}, later {later}");
    assert!(ringing > 0.005 && later < ringing / 10.0 && later > 0.0);
    assert!(loudest(&heard[6 * 48_000..]) <= 0.0);
}

#[test]
fn a_cut_inside_a_clip_with_an_equalizer_and_an_echo_is_not_heard() {
    let (mut studio, id) = one_tone(linear());
    let whole = everything_heard(&studio.timeline, &studio.assets);
    studio.edit(&[EditCommand::Split {
        clip: id,
        at: ms(2517),
    }]);
    let cut = everything_heard(&studio.timeline, &studio.assets);
    let difference = difference_db(&whole, &cut);
    println!("a cut differs by {difference:.1} dB");
    assert!(difference < -60.0, "{difference} dB");
}

#[test]
fn every_track_and_the_total_are_measured_before_the_limit() {
    let (mut studio, assets) = Studio::new(|folder| {
        vec![
            tone(folder, "loud.wav", 440.0, 0.8, 3),
            tone(folder, "low.wav", 440.0, 0.4, 3),
        ]
    });
    let state = |gain_db| TrackState {
        gain_db,
        ..TrackState::default()
    };
    studio.track(state(0.0), vec![clip(&assets[0], 0, 2000, 0, (1, 1))]);
    studio.track(state(0.0), vec![clip(&assets[1], 0, 1000, 0, (1, 1))]);
    let silenced = TrackState {
        muted: true,
        ..TrackState::default()
    };
    studio.track(silenced, vec![clip(&assets[1], 0, 1000, 0, (1, 1))]);
    let blocks = from_block(&studio, 0, true);
    let levels = &blocks[1].levels;
    assert_eq!(levels.master.len(), SOUND_BLOCK / LEVEL_WINDOW);
    let near = |peak: [f32; 2], wanted: f32| (peak[0] - wanted).abs() < 0.01;
    assert_eq!(levels.tracks.len(), 2);
    assert!(near(levels.tracks[0].1[0], 0.8) && near(levels.tracks[1].1[0], 0.4));
    assert!(near(levels.master[0], 1.2), "{:?}", levels.master);
    assert!(loudest(&blocks[1].samples) < 1.0);
    let later = &blocks[6].levels;
    assert!(near(later.master[0], 0.8) && near(later.tracks[1].1[0], 0.0));
    let unmeasured = &from_block(&studio, 0, false)[1].levels;
    assert_eq!(*unmeasured, BlockLevels::default());
}

#[test]
#[ignore = "measures time"]
fn the_cost_of_eight_tracks_with_every_effect() {
    let (mut studio, assets) = Studio::new(|folder| vec![talk(folder, 60)]);
    let cost = |studio: &Studio, what: &str| {
        for metered in [false, true] {
            let started = Instant::now();
            let blocks = from_block(studio, 0, metered);
            let seconds = time_of(blocks.len() * SOUND_BLOCK).as_seconds();
            let took = started.elapsed().as_secs_f64();
            let share = took / seconds * 100.0;
            println!("{what}, metered {metered}: {share:.2} % of real time");
        }
        for block in [100, 200] {
            let cancel = CancelFlag::default();
            let scene = Scene {
                timeline: &studio.timeline,
                assets: &studio.assets,
                unreadable: Unreadable::Fail,
                cancel: &cancel,
                metered: true,
            };
            let started = Instant::now();
            Mixer::starting(scene, block).next_block().unwrap();
            println!("{what}, a seek to block {block}: {:?}", started.elapsed());
        }
    };
    let voice = |start: i64| clip(&assets[0], start * 7, 59_000, start, (1, 1));
    let mut clips: Vec<Clip> = Vec::new();
    for index in 0..8 {
        let own = voice(index);
        clips.push(own.clone());
        studio.track(TrackState::default(), vec![own]);
    }
    cost(&studio, "8 plain tracks");
    for own in &clips {
        let mut sound = own.sound.clone();
        sound.effects = all_effects();
        studio.edit(&[EditCommand::SetSound {
            clip: own.id,
            sound,
        }]);
    }
    cost(&studio, "8 clips with every effect");
    let tracks: Vec<_> = studio.timeline.tracks().iter().map(|own| own.id).collect();
    for id in tracks {
        let state = on_track(all_effects());
        studio.edit(&[EditCommand::SetTrackState { id, state }]);
    }
    cost(&studio, "8 clips and 8 tracks with every effect");
}

#[test]
fn effects_come_after_ramps_backwards_playback_and_the_kept_pitch() {
    let (mut studio, assets) = Studio::new(|folder| vec![talk(folder, 30)]);
    let mut own = clip(&assets[0], 0, 9000, 2000, (1, 1));
    own.sound.gain_db = Animated::Fixed(-20.0);
    studio.track(TrackState::default(), vec![own.clone()]);
    let point = |at, rate| RatePoint {
        at: ms(at),
        rate,
        easing: Easing::Smooth,
    };
    let ramp = own.ramped(&[point(1000, 1.0), point(3000, 2.5), point(6000, 0.5)]);
    let paces = [
        (Direction::Forward, ramp, false),
        (Direction::Backward, None, false),
        (Direction::Forward, None, true),
        (Direction::Backward, None, true),
    ];
    for (direction, ramp, keep_pitch) in paces {
        let what = format!("{direction:?} {} {keep_pitch}", ramp.is_some());
        let sound = |effects| EditCommand::SetSound {
            clip: own.id,
            sound: Sound {
                effects,
                ..own.sound.clone()
            },
        };
        studio.edit(&[
            sound(SoundEffects::default()),
            EditCommand::SetPace {
                clip: own.id,
                speed: Speed::new(3, 2).unwrap(),
                pace: Pace {
                    direction,
                    ramp,
                    keep_pitch,
                },
                ripple: true,
            },
        ]);
        let mut expected = samples(from_block(&studio, 0, false));
        let turned = |samples: &mut [[f32; 2]], gain: f32| {
            let values = samples.as_flattened_mut().iter_mut();
            values.for_each(|value| *value *= gain);
        };
        turned(&mut expected, 10.0);
        SoundRack::of(&all_effects())
            .unwrap()
            .process(&mut expected);
        turned(&mut expected, 0.1);
        studio.edit(&[sound(all_effects())]);
        let whole = samples(from_block(&studio, 0, false));
        assert!(loudest(&whole) > 0.01, "{what}");
        let difference = difference_db(&expected, &whole);
        println!("{what}: {difference:.1} dB from the effects on its sound");
        assert!(difference < -60.0, "{what}: {difference} dB");
        for block in [5, 14] {
            let late = samples(from_block(&studio, block, false));
            let whole = &whole[block * SOUND_BLOCK..];
            if keep_pitch {
                let change = power_db(&late) - power_db(whole);
                println!("{what} from block {block}: {change:.2} dB louder");
                assert!(change.abs() < 0.5, "{what} {block}: {change} dB");
                continue;
            }
            let difference = difference_db(whole, &late);
            println!("{what} from block {block}: {difference:.1} dB");
            assert!(difference < -40.0, "{what} {block}: {difference} dB");
        }
    }
}
