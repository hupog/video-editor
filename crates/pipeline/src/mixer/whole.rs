use super::Unreadable;
use audio::{Heard, frames, heard_clips, limit, time_of};
use domain::{
    Asset, AssetId, CancelFlag, Content, Sequence, SequenceId, TimeCode, TimeRange, Timeline, Track,
};
use media_io::{AudioFormat, read_audio};
use nnnoiseless::DenoiseState;
use std::collections::HashMap;
use std::sync::Arc;

const FORMAT: AudioFormat = AudioFormat {
    sample_rate: audio::SAMPLE_RATE,
    channels: 2,
};
const WINDOW: usize = 480;
const SPEECH_LEVEL: f32 = 0.015;
const LOWERING: usize = 15;
const WAITING: usize = 40;
const RAISING: usize = 50;
const FULL_SCALE: f32 = 32_768.0;

pub(crate) fn whole_mix(
    timeline: &Timeline,
    assets: &HashMap<AssetId, Asset>,
    unreadable: Unreadable,
) -> Vec<[f32; 2]> {
    let mut mixing = Whole {
        timeline,
        assets,
        unreadable,
        mixed: HashMap::new(),
    };
    let mut output = mixing.layered(timeline.tracks(), timeline.duration(), false);
    limit(&mut output);
    output
}

struct Whole<'a> {
    timeline: &'a Timeline,
    assets: &'a HashMap<AssetId, Asset>,
    unreadable: Unreadable,
    mixed: HashMap<(SequenceId, bool), Arc<Vec<[f32; 2]>>>,
}

impl<'a> Whole<'a> {
    fn layered(&mut self, tracks: &'a [Track], length: TimeCode, clean: bool) -> Vec<[f32; 2]> {
        let mut output = vec![[0.0; 2]; frames(length)];
        let (lowered, voices): (Vec<_>, Vec<_>) = heard_clips(self.timeline, tracks)
            .into_iter()
            .partition(|heard| heard.clip.sound.duck_db > 0.0);
        for heard in voices {
            self.add(&heard, clean, None, &mut output);
        }
        let ducking = (!lowered.is_empty()).then(|| Ducking::under(&output));
        for heard in lowered {
            self.add(&heard, clean, ducking.as_ref(), &mut output);
        }
        output
    }

    fn add(
        &mut self,
        heard: &Heard<'a>,
        clean: bool,
        ducking: Option<&Ducking>,
        output: &mut [[f32; 2]],
    ) {
        let Some(range) = heard.clip.source_range() else {
            return;
        };
        let clean = clean || heard.clean_voice;
        let samples = match heard.clip.content {
            Content::Asset { asset_id, .. } => self.recording(asset_id, clean, range),
            Content::Nested { sequence, .. } => {
                let sequence = self.timeline.sequence(sequence).unwrap();
                self.nested(sequence, range, clean)
            }
            _ => return,
        };
        mix_clip(heard, &samples, ducking, output);
    }

    fn nested(&mut self, sequence: &'a Sequence, range: TimeRange, clean: bool) -> Vec<[f32; 2]> {
        let key = (sequence.id(), clean);
        let whole = self.mixed.get(&key).cloned().unwrap_or_else(|| {
            let mixed = self.layered(sequence.tracks(), sequence.duration(), clean);
            Arc::clone(self.mixed.entry(key).insert_entry(Arc::new(mixed)).get())
        });
        let (start, end) = (frames(range.start()), frames(range.end()));
        let mut samples = whole[start.min(whole.len())..end.min(whole.len())].to_vec();
        samples.resize(end - start, [0.0; 2]);
        samples
    }

    fn recording(&self, asset: AssetId, clean: bool, range: TimeRange) -> Vec<[f32; 2]> {
        let path = &self.assets[&asset].path;
        match read_audio(path, Some(range), FORMAT, &CancelFlag::default()) {
            Ok(mut samples) => {
                if clean {
                    clean_voice(&mut samples, FORMAT.channels);
                }
                samples.as_chunks::<2>().0.to_vec()
            }
            Err(_) if self.unreadable == Unreadable::Silence => Vec::new(),
            Err(error) => panic!("{error}"),
        }
    }
}

fn position(time: TimeCode) -> i64 {
    let frames = i128::from(time.ticks()) * 48_000 / i128::from(domain::TICKS_PER_SECOND);
    i64::try_from(frames).unwrap()
}

struct Ducking {
    amounts: Vec<f32>,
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
    fn under(voice: &[[f32; 2]]) -> Self {
        let mut amounts: Vec<f32> = voice
            .chunks(WINDOW)
            .map(|window| f32::from(u8::from(is_loud(window))))
            .collect();
        let mut since = usize::MAX;
        for amount in &mut amounts {
            since = if *amount > 0.0 {
                0
            } else {
                since.saturating_add(1)
            };
            *amount = ramp(since.saturating_sub(WAITING), RAISING);
        }
        let mut until = usize::MAX;
        for amount in amounts.iter_mut().rev() {
            until = if *amount >= 1.0 {
                0
            } else {
                until.saturating_add(1)
            };
            *amount = amount.max(ramp(until, LOWERING));
        }
        Self { amounts }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "positions inside one window are small"
    )]
    fn gain(&self, frame: usize, decibels: f32) -> f32 {
        let at = |window: usize| self.amounts.get(window).copied().unwrap_or(0.0);
        let (window, part) = (frame / WINDOW, (frame % WINDOW) as f32 / WINDOW as f32);
        let amount = at(window) + (at(window + 1) - at(window)) * part;
        10_f32.powf(-decibels * amount / 20.0)
    }
}

fn clean_voice(samples: &mut [f32], channels: usize) {
    const FRAME: usize = DenoiseState::FRAME_SIZE;
    let length = samples.len() / channels.max(1);
    for channel in 0..channels {
        let mut state = DenoiseState::new();
        let mut input = [0.0_f32; FRAME];
        let mut output = [0.0_f32; FRAME];
        for block in 0..=length.div_ceil(FRAME) {
            for (offset, value) in input.iter_mut().enumerate() {
                let index = (block * FRAME + offset) * channels + channel;
                *value = samples.get(index).copied().unwrap_or(0.0) * FULL_SCALE;
            }
            state.process_frame(&mut output, &input);
            let Some(previous) = block.checked_sub(1) else {
                continue;
            };
            for (offset, value) in output.iter().enumerate() {
                let index = (previous * FRAME + offset) * channels + channel;
                if let Some(sample) = samples.get_mut(index) {
                    *sample = value / FULL_SCALE;
                }
            }
        }
    }
}

fn mix_clip(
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
