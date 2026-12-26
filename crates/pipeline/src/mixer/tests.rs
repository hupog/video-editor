use super::whole::whole_mix;
use super::*;
use crate::exporter::common::{flashing_source, ms};
use domain::{
    Animated, AssetCatalog, Canvas, Clip, ClipId, Easing, EditCommand, Keyframe, MediaProbe,
    Placement, SequenceId, Speed, TrackId, TrackKind, TrackState, apply,
};
use media_io::Probe;
use std::path::Path;
use tempfile::TempDir;

type Assets = HashMap<AssetId, Asset>;

pub(crate) fn everything_heard(timeline: &Timeline, assets: &Assets) -> Vec<[f32; 2]> {
    heard_from(timeline, assets, 0, Unreadable::Fail).unwrap()
}

fn heard_from(
    timeline: &Timeline,
    assets: &Assets,
    block: usize,
    unreadable: Unreadable,
) -> Result<Vec<[f32; 2]>, MediaError> {
    let cancel = CancelFlag::default();
    let scene = Scene {
        timeline,
        assets,
        unreadable,
        cancel: &cancel,
        metered: false,
    };
    let mut mixer = Mixer::starting(scene, block);
    let mut heard = Vec::new();
    while let Some(block) = mixer.next_block()? {
        heard.extend(block);
    }
    Ok(heard)
}

pub(crate) fn recorded(
    folder: &Path,
    name: &str,
    rate: u32,
    channels: u16,
    samples: &[i16],
) -> Asset {
    let path = folder.join(name);
    let size = u32::try_from(samples.len() * 2).unwrap();
    let mut file = b"RIFF".to_vec();
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(channels) * 2).to_le_bytes());
    file.extend((channels * 2).to_le_bytes());
    file.extend(b"\x10\0data");
    file.extend(size.to_le_bytes());
    file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    std::fs::write(&path, file).unwrap();
    asset(&path)
}

pub(super) fn talk(folder: &Path, rate: u32, channels: u16, seconds: u32) -> Asset {
    let mut seed = rate;
    let mut samples = Vec::new();
    for index in 0..rate * seconds {
        let loud = index / (rate / 10) % 23 < 9;
        for _ in 0..channels {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = i16::from_ne_bytes([0, seed.to_be_bytes()[0]]);
            samples.push(if loud { noise / 2 } else { noise / 200 });
        }
    }
    let name = format!("talk-{rate}-{channels}.wav");
    recorded(folder, &name, rate, channels, &samples)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a synthetic voice needs no exact values"
)]
fn vowels(folder: &Path, rate: u32, seconds: u32) -> Asset {
    let samples: Vec<_> = (0..rate * seconds)
        .map(|index| {
            let time = f64::from(index) / f64::from(rate);
            let turn = std::f64::consts::TAU * time;
            let speaking = if index / (rate / 10) % 23 < 14 {
                (turn * 1.5).sin().abs()
            } else {
                0.0
            };
            let tones =
                (1..10).map(|tone| (turn * 140.0 * f64::from(tone)).sin() / f64::from(tone));
            let hum = (turn * 50.0).sin() * 0.01;
            ((tones.sum::<f64>() * 0.2 * speaking + hum) * 32_767.0) as i16
        })
        .collect();
    recorded(folder, &format!("vowels-{rate}.wav"), rate, 1, &samples)
}

pub(super) fn asset(path: &Path) -> Asset {
    Asset {
        id: AssetId::generate(),
        path: path.to_owned(),
        content_hash: String::new(),
        info: Probe.probe(path).unwrap(),
    }
}

pub(crate) fn clip(asset: &Asset, start: i64, length: i64, from: i64, speed: (u32, u32)) -> Clip {
    let content = Content::Asset {
        asset_id: asset.id,
        source_start: ms(from),
        speed: Speed::new(speed.0, speed.1).unwrap(),
    };
    Clip::new(ClipId::generate(), ms(start), ms(length), content)
}

pub(crate) struct Studio {
    pub(crate) assets: Assets,
    pub(crate) timeline: Timeline,
    _folder: TempDir,
}

impl Studio {
    pub(crate) fn new(make: impl FnOnce(&Path) -> Vec<Asset>) -> (Self, Vec<Asset>) {
        let folder = TempDir::new().unwrap();
        let assets = make(folder.path());
        let studio = Self {
            assets: assets
                .iter()
                .map(|asset| (asset.id, asset.clone()))
                .collect(),
            timeline: Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap(),
            _folder: folder,
        };
        (studio, assets)
    }

    pub(crate) fn edit(&mut self, commands: &[EditCommand]) {
        let assets = self.assets.iter();
        let catalog: AssetCatalog = assets.map(|(id, asset)| (*id, asset.facts())).collect();
        self.timeline = apply(&self.timeline, commands, &catalog).unwrap();
    }

    pub(crate) fn track(&mut self, state: TrackState, clips: Vec<Clip>) {
        let id = TrackId::generate();
        let clips = clips.into_iter().map(|clip| (id, clip)).collect();
        self.edit(&[
            EditCommand::AddTrack {
                id,
                kind: TrackKind::Audio,
                name: "sound".into(),
                index: usize::MAX,
            },
            EditCommand::AddClips {
                clips,
                placement: Placement::Strict,
            },
            EditCommand::SetTrackState { id, state },
        ]);
    }

    pub(crate) fn nest(&mut self, clips: &[ClipId]) -> Clip {
        let sequence = SequenceId::generate();
        self.edit(&[EditCommand::Nest {
            clips: clips.to_vec(),
            sequence,
        }]);
        let mut clips = self.timeline.clips().map(|(_, clip)| clip);
        let holds = |clip: &&Clip| matches!(clip.content, Content::Nested { sequence: held, .. } if held == sequence);
        clips.find(holds).unwrap().clone()
    }

    fn set_duck(&mut self, clip: &Clip, duck_db: f32) {
        let mut sound = clip.sound.clone();
        sound.duck_db = duck_db;
        let clip = clip.id;
        self.edit(&[EditCommand::SetSound { clip, sound }]);
    }

    pub(super) fn whole(&self) -> Vec<[f32; 2]> {
        whole_mix(&self.timeline, &self.assets, Unreadable::Fail)
    }

    pub(super) fn windowed(&self, block: usize) -> Vec<[f32; 2]> {
        heard_from(&self.timeline, &self.assets, block, Unreadable::Fail).unwrap()
    }
}

pub(super) fn worst(left: &[[f32; 2]], right: &[[f32; 2]]) -> f32 {
    assert_eq!(left.len(), right.len());
    let pairs = left.as_flattened().iter().zip(right.as_flattened());
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

pub(crate) fn assert_identical(left: &[[f32; 2]], right: &[[f32; 2]]) {
    let difference = worst(left, right);
    assert!(difference <= 0.0, "differs by {difference}");
}

pub(crate) fn difference_db(whole: &[[f32; 2]], other: &[[f32; 2]]) -> f64 {
    assert_eq!(whole.len(), other.len());
    let energy = |value: f32| f64::from(value).powi(2);
    let pairs = whole.as_flattened().iter().zip(other.as_flattened());
    let difference: f64 = pairs.map(|(a, b)| energy(a - b)).sum();
    let total: f64 = whole.as_flattened().iter().copied().map(energy).sum();
    10.0 * (difference / total).log10()
}

pub(super) fn assert_heard(samples: &[[f32; 2]]) {
    let loud = samples.iter().filter(|sample| sample[0].abs() > 0.05);
    assert!(loud.count() > samples.len() / 50, "nothing is heard");
}

fn busy_studio(clean: bool) -> Studio {
    let (mut studio, assets) = Studio::new(|folder| {
        vec![
            talk(folder, 48_000, 2, 30),
            vowels(folder, 44_100, 30),
            asset(&flashing_source(folder, 20)),
        ]
    });
    let (voice, phone, video) = (&assets[0], &assets[1], &assets[2]);
    let mut faded = clip(voice, 0, 5321, 1003, (1, 1));
    faded.sound.fade_in = ms(777);
    faded.sound.fade_out = ms(901);
    faded.sound.gain_db = Animated::Keyframes(
        [(300, -9.0), (1700, 3.0), (4100, -20.0)]
            .map(|(at, value)| Keyframe {
                at: ms(at),
                value,
                easing: Easing::Linear,
            })
            .into(),
    );
    let mut cleaned = clip(voice, 5321, 3000, 400, (1, 1));
    cleaned.sound.clean_voice = clean;
    let mut slow = clip(phone, 10_633, 3777, 2000, (1, 2));
    slow.sound.clean_voice = clean;
    let fast = clip(voice, 8321, 2311, 7000, (17, 10));
    studio.track(TrackState::default(), vec![faded, cleaned, fast, slow]);
    let quieter = TrackState {
        gain_db: -6.0,
        ..TrackState::default()
    };
    let inside = clip(voice, 2000, 1500, 2500, (1, 1));
    studio.track(quieter, vec![inside, clip(video, 4000, 6000, 1500, (1, 1))]);
    let muted = TrackState {
        muted: true,
        ..TrackState::default()
    };
    studio.track(muted, vec![clip(phone, 0, 20_000, 0, (1, 1))]);
    let mut music = clip(phone, 700, 26_000, 1000, (1, 1));
    music.sound.duck_db = 12.0;
    music.sound.fade_out = ms(3000);
    studio.track(TrackState::default(), vec![music]);
    studio
}

fn add_nested(studio: &mut Studio, fast: bool) {
    let mut assets = studio.assets.values();
    let is_voice = |asset: &&Asset| asset.path.to_string_lossy().contains("48000");
    let voice = assets.find(is_voice).unwrap().clone();
    let speech = clip(&voice, 15_000, 6000, 3000, (1, 1));
    let mut bed = clip(&voice, 15_500, 5000, 12_000, (1, 1));
    bed.sound.duck_db = 18.0;
    let ids = [speech.id, bed.id];
    studio.track(TrackState::default(), vec![speech]);
    studio.track(TrackState::default(), vec![bed]);
    let nested = studio.nest(&ids);
    if fast {
        studio.edit(&[EditCommand::SetSpeed {
            clip: nested.id,
            speed: Speed::new(3, 2).unwrap(),
            ripple: false,
        }]);
    } else {
        studio.set_duck(&nested, 9.0);
    }
}

#[test]
fn the_sound_in_windows_is_the_sound_mixed_at_once() {
    let mut studio = busy_studio(true);
    add_nested(&mut studio, true);
    let whole = studio.whole();
    assert_heard(&whole);
    assert_identical(&whole, &studio.windowed(0));
}

#[test]
fn a_lowered_sequence_inside_another_one_is_the_same_in_windows() {
    let mut studio = busy_studio(false);
    add_nested(&mut studio, false);
    let everything: Vec<_> = studio.timeline.clips().map(|(_, clip)| clip.id).collect();
    let outer = studio.nest(&everything);
    studio.edit(&[EditCommand::SetSpeed {
        clip: outer.id,
        speed: Speed::new(4, 5).unwrap(),
        ripple: true,
    }]);
    let whole = studio.whole();
    assert_heard(&whole);
    assert_identical(&whole, &studio.windowed(0));
}

#[test]
fn playback_that_starts_anywhere_sounds_like_the_whole() {
    let mut studio = busy_studio(false);
    add_nested(&mut studio, true);
    let whole = studio.whole();
    for block in [1, 7, 21, 34, 43, 58, 70] {
        let late = studio.windowed(block);
        let difference = difference_db(&whole[block * SOUND_BLOCK..], &late);
        println!("from block {block}: {difference} dB");
        assert!(difference < -30.0, "{difference} dB from block {block}");
    }
}

#[test]
fn a_voice_cleaned_from_the_middle_sounds_like_the_whole() {
    let (mut studio, assets) = Studio::new(|folder| vec![vowels(folder, 48_000, 30)]);
    let mut cleaned = clip(&assets[0], 0, 25_000, 1000, (1, 1));
    cleaned.sound.clean_voice = true;
    studio.track(TrackState::default(), vec![cleaned]);
    let whole = studio.whole();
    for block in [3, 20, 41, 77] {
        let late = studio.windowed(block);
        let difference = difference_db(&whole[block * SOUND_BLOCK..], &late);
        println!("cleaned from block {block}: {difference} dB");
        assert!(difference < -20.0, "{difference} dB from block {block}");
    }
}

#[test]
fn forty_pieces_of_a_lowered_sequence_do_not_mix_it_forty_times() {
    let (mut studio, assets) = Studio::new(|folder| vec![asset(&flashing_source(folder, 100))]);
    let mut music = clip(&assets[0], 0, 80_000, 4000, (1, 1));
    music.sound.duck_db = 6.0;
    let voice = clip(&assets[0], 0, 80_000, 0, (1, 1));
    let ids = [music.id, voice.id];
    studio.track(TrackState::default(), vec![voice]);
    studio.track(TrackState::default(), vec![music]);
    let nested = studio.nest(&ids);
    studio.set_duck(&nested, 1.0);
    let timed = |studio: &Studio| {
        let started = std::time::Instant::now();
        let heard = studio.windowed(0);
        (heard, started.elapsed())
    };
    let (_, once) = timed(&studio);
    for second in (2..80).step_by(2) {
        let at = ms(second * 1000);
        let mut clips = studio.timeline.clips();
        let crossed = clips.find(|(_, clip)| clip.start < at && at < clip.end());
        let clip = crossed.unwrap().1.id;
        drop(clips);
        studio.edit(&[EditCommand::Split { clip, at }]);
    }
    assert_eq!(studio.timeline.clips().count(), 40);
    let (pieces, split) = timed(&studio);
    println!("once {once:?}, in forty pieces {split:?}");
    assert!(split < once * 8, "once {once:?}, in forty pieces {split:?}");
    assert!(worst(&studio.whole(), &pieces) < 1e-6);
}

#[test]
fn a_missing_file_is_silent_in_the_preview_and_an_error_in_the_export() {
    let (mut studio, assets) = Studio::new(|folder| vec![talk(folder, 48_000, 2, 1)]);
    studio.track(
        TrackState::default(),
        vec![clip(&assets[0], 0, 1000, 0, (1, 1))],
    );
    studio.assets.values_mut().next().unwrap().path = "missing.wav".into();
    let heard = |unreadable| heard_from(&studio.timeline, &studio.assets, 0, unreadable);
    let silent = heard(Unreadable::Silence).unwrap();
    assert_identical(&silent, &vec![[0.0; 2]; 48_000]);
    assert!(heard(Unreadable::Fail).is_err());
    let cancel = CancelFlag::default();
    let scene = Scene {
        timeline: &studio.timeline,
        assets: &studio.assets,
        unreadable: Unreadable::Fail,
        cancel: &cancel,
        metered: false,
    };
    assert!(check_recordings(scene).is_err());
}

#[test]
fn a_cancelled_mix_stops_instead_of_giving_silence() {
    let (mut studio, recordings) =
        Studio::new(|folder| vec![recorded(folder, "a.wav", 48_000, 2, &[6553; 96_000])]);
    let heard = clip(&recordings[0], 0, 1000, 0, (1, 1));
    studio.track(TrackState::default(), vec![heard]);
    let cancel = CancelFlag::default();
    cancel.cancel();
    let scene = Scene {
        timeline: &studio.timeline,
        assets: &studio.assets,
        unreadable: Unreadable::Silence,
        cancel: &cancel,
        metered: false,
    };
    let stopped = Mixer::starting(scene, 0).next_block();
    assert!(matches!(stopped, Err(MediaError::Cancelled)));
}
