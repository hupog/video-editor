mod beats;
mod clean;
mod duck;
mod heard;
mod loudness;
mod output;
mod recorder;
mod sync;

pub use beats::{BEAT_RATE, LONGEST_MUSIC, beats};
pub use clean::clean_voice;
pub use duck::Ducking;
pub use heard::{Heard, heard_clips};
pub use loudness::{loudness, normalize};
pub use output::{AudioOutput, OutputError};
pub use recorder::{RecordError, Recorder, SPEECH_RATE};
pub use sync::{SYNC_RATE, SoundPrint, offsets};

use domain::{Clip, TICKS_PER_SECOND, TimeCode};

pub const SAMPLE_RATE: u32 = 48_000;
const KNEE: f32 = 0.8;

fn position(time: TimeCode) -> i64 {
    let frames = i128::from(time.ticks()) * i128::from(SAMPLE_RATE) / i128::from(TICKS_PER_SECOND);
    i64::try_from(frames).unwrap_or(i64::MAX)
}

pub fn frames(time: TimeCode) -> usize {
    usize::try_from(position(time)).unwrap_or(0)
}

fn time_of(frame: usize) -> TimeCode {
    let frame = i64::try_from(frame).unwrap_or(i64::MAX);
    TimeCode::from_ticks(frame.saturating_mul(TICKS_PER_SECOND / i64::from(SAMPLE_RATE)))
}

fn level(gain_db: f32) -> f32 {
    10_f32.powf(gain_db / 20.0)
}

fn gain(clip: &Clip, at: TimeCode) -> f32 {
    let ramp = |elapsed: TimeCode, length: TimeCode| {
        if length <= TimeCode::ZERO {
            return 1.0;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a gain needs no more than f32 precision"
        )]
        let progress = (elapsed.as_seconds() / length.as_seconds()) as f32;
        progress.clamp(0.0, 1.0)
    };
    level(clip.sound.gain_db.sample(at))
        * ramp(at, clip.sound.fade_in)
        * ramp(clip.duration - at, clip.sound.fade_out)
}

pub fn mix_clip(
    heard: &Heard<'_>,
    source: &[[f32; 2]],
    ducking: Option<&Ducking>,
    output: &mut [[f32; 2]],
) {
    const BLOCK: usize = 64;
    let limit = i64::try_from(output.len()).unwrap_or(i64::MAX);
    let first = heard.from.map_or(0, position).max(0);
    let last = heard.to.map_or(limit, position).min(limit);
    let source = resampled(source, frames(heard.clip.duration));
    let mut at = position(heard.start());
    for (block, from) in source.chunks(BLOCK).enumerate() {
        let start = at;
        at += i64::try_from(from.len()).unwrap_or(i64::MAX);
        let shown = start.max(first)..at.min(last);
        if shown.is_empty() {
            continue;
        }
        let ducked = ducking.map_or(1.0, |ducking| {
            let frame = usize::try_from(start).unwrap_or(0);
            ducking.gain(frame, heard.clip.sound.duck_db)
        });
        let gain = heard.gain(time_of(block * BLOCK)) * ducked;
        let index = |frame: i64| usize::try_from(frame).unwrap_or(0);
        let to = &mut output[index(shown.start)..index(shown.end)];
        for (to, from) in to.iter_mut().zip(&from[index(shown.start - start)..]) {
            to[0] += from[0] * gain;
            to[1] += from[1] * gain;
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "positions stay far below the f64 integer limit"
)]
fn resampled(source: &[[f32; 2]], length: usize) -> Vec<[f32; 2]> {
    if source.len().abs_diff(length) <= 2 || source.is_empty() {
        return source.iter().take(length).copied().collect();
    }
    let step = source.len() as f64 / length.max(1) as f64;
    (0..length)
        .map(|index| {
            let position = index as f64 * step;
            let left = source[(position as usize).min(source.len() - 1)];
            let right = source[(position as usize + 1).min(source.len() - 1)];
            let part = position.fract() as f32;
            [0, 1].map(|channel| left[channel] + (right[channel] - left[channel]) * part)
        })
        .collect()
}

pub fn limit(samples: &mut [[f32; 2]]) {
    for value in samples.iter_mut().flatten() {
        let level = value.abs();
        if level > KNEE {
            let over = (level - KNEE) / (1.0 - KNEE);
            *value = value.signum() * (KNEE + (1.0 - KNEE) * over / (1.0 + over));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{
        Animated, AssetCatalog, AssetFacts, AssetId, Canvas, ClipId, Content, EditCommand,
        Placement, SequenceId, Speed, Timeline, TrackId, TrackKind, TrackState, apply,
    };

    fn clip(start: i64, duration: i64) -> Clip {
        Clip::new(
            ClipId::generate(),
            TimeCode::from_millis(start),
            TimeCode::from_millis(duration),
            Content::Asset {
                asset_id: AssetId::generate(),
                source_start: TimeCode::ZERO,
                speed: Speed::NORMAL,
            },
        )
    }

    #[test]
    fn clips_are_placed_scaled_and_summed() {
        let mut quiet = clip(1000, 1000);
        quiet.sound.gain_db = Animated::Fixed(-20.0);
        let source = vec![[1.0, 0.5]; 48_000];
        let mut output = vec![[0.25, 0.0]; 96_000];
        mix_clip(&Heard::alone(&quiet), &source, None, &mut output);
        assert!((output[47_999][0] - 0.25).abs() < f32::EPSILON);
        assert!((output[48_000][0] - 0.35).abs() < 1e-4);
        assert!((output[95_999][1] - 0.05).abs() < 1e-4);
    }

    #[test]
    fn fades_start_and_end_in_silence() {
        let mut faded = clip(0, 1000);
        faded.sound.fade_in = TimeCode::from_millis(500);
        faded.sound.fade_out = TimeCode::from_millis(500);
        let mut output = vec![[0.0; 2]; 48_000];
        mix_clip(
            &Heard::alone(&faded),
            &vec![[1.0; 2]; 48_000],
            None,
            &mut output,
        );
        assert!(output[0][0] < 0.01 && output[47_999][0] < 0.01);
        assert!((output[12_000][0] - 0.5).abs() < 0.01);
        assert!(output[24_000][0] > 0.99);
    }

    #[test]
    fn a_faster_clip_uses_all_its_source() {
        let mut output = vec![[0.0; 2]; 24_000];
        let mut source = vec![[0.2; 2]; 48_000];
        source[47_990..].fill([0.9; 2]);
        mix_clip(&Heard::alone(&clip(0, 500)), &source, None, &mut output);
        assert!(output[23_999][0] > 0.8);
    }

    #[test]
    fn the_track_volume_applies_to_its_clips() {
        let canvas = Canvas::VERTICAL;
        let base = Timeline::new(SequenceId::generate(), canvas).unwrap();
        let track = TrackId::generate();
        let clip = clip(0, 500);
        let Content::Asset { asset_id, .. } = clip.content else {
            panic!("the clip plays media");
        };
        let facts = AssetFacts {
            duration: None,
            has_video: false,
            has_audio: true,
        };
        let commands = [
            EditCommand::AddTrack {
                id: track,
                kind: TrackKind::Audio,
                name: "A1".into(),
                index: 0,
            },
            EditCommand::AddClips {
                clips: vec![(track, clip)],
                placement: Placement::Strict,
            },
            EditCommand::SetTrackState {
                id: track,
                state: TrackState {
                    gain_db: -20.0,
                    ..TrackState::default()
                },
            },
        ];
        let timeline = apply(&base, &commands, &AssetCatalog::from([(asset_id, facts)])).unwrap();
        let mut output = vec![[0.0; 2]; 24_000];
        for heard in heard_clips(&timeline, timeline.tracks()) {
            mix_clip(&heard, &vec![[1.0; 2]; 24_000], None, &mut output);
        }
        assert!((output[12_000][0] - 0.1).abs() < 1e-4);
    }

    #[test]
    fn the_limiter_keeps_quiet_sound_and_never_clips() {
        let mut samples = vec![[0.5, -0.7], [3.0, -50.0]];
        limit(&mut samples);
        assert_eq!(samples[0], [0.5, -0.7]);
        assert!(samples[1].iter().all(|value| value.abs() < 1.0));
    }
}
