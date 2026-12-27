use super::Drafting;
use super::options::{AdjustClips, Property, checked, one};
use domain::{
    BANDS, Band, Clip, Compressor, DeEsser, EditCommand, Equalizer, Gate, Reverb, SoundEffects,
    Track, TrackId, TrackKind,
};
use std::fmt::Write;

const RELEASE_MS: f32 = 200.0;
const HISS_HZ: f32 = 6500.0;

fn within<const N: usize>(values: &[f32], ranges: [(f32, f32); N]) -> Result<[f32; N], String> {
    let values = <[f32; N]>::try_from(values).map_err(|_| format!("send {N} numbers, or none"))?;
    for (value, (least, most)) in values.iter().zip(ranges) {
        checked(*value, &(least..=most))?;
    }
    Ok(values)
}

fn equalizer(values: &[f32]) -> Result<Equalizer, String> {
    let (cuts, bands) = values.split_at_checked(2).ok_or("send both cuts")?;
    let (bands, rest) = bands.as_chunks::<3>();
    if !rest.is_empty() || bands.len() > BANDS {
        return Err(format!(
            "send three numbers for each of up to {BANDS} bands"
        ));
    }
    let [low_cut_hz, high_cut_hz] = within(cuts, [(20.0, 2000.0), (1000.0, 20_000.0)])?;
    let mut equalizer = Equalizer {
        low_cut_hz,
        high_cut_hz,
        bands: [250.0, 3000.0, 9000.0].map(|hz| Band {
            hz,
            gain_db: 0.0,
            sharpness: 1.0,
        }),
    };
    for (band, values) in equalizer.bands.iter_mut().zip(bands) {
        let ranges = [(20.0, 20_000.0), (-24.0, 24.0), (0.3, 6.0)];
        let [hz, gain_db, sharpness] = within(values, ranges)?;
        *band = Band {
            hz,
            gain_db,
            sharpness,
        };
    }
    Ok(equalizer)
}

pub(super) fn shaped(
    effects: &mut SoundEffects,
    property: Property,
    values: &[f32],
) -> Result<(), String> {
    let on = !values.is_empty();
    match property {
        Property::Pan if on => effects.pan = one(values, -100.0..=100.0)? / 100.0,
        Property::Pan => effects.pan = 0.0,
        Property::NoiseGate => {
            let gate = on.then(|| within(values, [(-80.0, 0.0)])).transpose()?;
            effects.gate = gate.map(|[threshold_db]| Gate {
                threshold_db,
                release_ms: RELEASE_MS,
            });
        }
        Property::DeEsser => {
            let lowered = on.then(|| within(values, [(0.0, 24.0)])).transpose()?;
            effects.de_esser = lowered.map(|[reduction_db]| DeEsser {
                hz: HISS_HZ,
                reduction_db,
            });
        }
        Property::Compressor => {
            let ranges = [(-60.0, 0.0), (1.0, 20.0), (0.0, 24.0)];
            let known = on.then(|| within(values, ranges)).transpose()?;
            effects.compressor = known.map(|[threshold_db, ratio, makeup_db]| Compressor {
                threshold_db,
                ratio,
                attack_ms: 8.0,
                release_ms: 150.0,
                makeup_db,
            });
        }
        Property::Reverb => {
            let ranges = [(0.0, 100.0), (0.1, 5.0)];
            let known = on.then(|| within(values, ranges)).transpose()?;
            effects.reverb = known.map(|[amount, seconds]| Reverb {
                seconds,
                amount: amount / 100.0,
            });
        }
        Property::Equalizer => effects.equalizer = on.then(|| equalizer(values)).transpose()?,
        _ => return Err("this property does not work on a track".into()),
    }
    Ok(())
}

pub(super) fn describe(text: &mut String, effects: &SoundEffects) {
    if let Some(Equalizer {
        low_cut_hz,
        high_cut_hz,
        bands,
    }) = effects.equalizer
    {
        let _ = write!(text, " equalizer {low_cut_hz} {high_cut_hz}");
        for band in bands.iter().filter(|band| band.gain_db.abs() > 0.0) {
            let _ = write!(text, " {} {} {}", band.hz, band.gain_db, band.sharpness);
        }
    }
    if let Some(gate) = effects.gate {
        let _ = write!(text, " noise_gate {}", gate.threshold_db);
    }
    if let Some(de_esser) = effects.de_esser {
        let _ = write!(text, " de_esser {}", de_esser.reduction_db);
    }
    if let Some(compressor) = effects.compressor {
        let Compressor {
            threshold_db,
            ratio,
            makeup_db,
            ..
        } = compressor;
        let _ = write!(text, " compressor {threshold_db} {ratio} {makeup_db}");
    }
    if let Some(reverb) = effects.reverb {
        let _ = write!(
            text,
            " reverb {:.0} {}",
            reverb.amount * 100.0,
            reverb.seconds
        );
    }
    if effects.pan.abs() > 0.0 {
        let _ = write!(text, " pan {:.0}", effects.pan * 100.0);
    }
}

pub(super) fn describe_clip(clip: &Clip) -> String {
    let mut own = String::new();
    describe(&mut own, &clip.sound.effects);
    if own.is_empty() {
        own
    } else {
        format!("  sound:{own}\n")
    }
}

impl Drafting {
    pub(super) fn numbered_track(&self, name: &str) -> Option<&Track> {
        let number: usize = name.strip_prefix('t')?.parse().ok()?;
        self.timeline.tracks().get(number.checked_sub(1)?)
    }

    pub(super) fn adjust_track(
        &mut self,
        id: TrackId,
        request: &AdjustClips,
    ) -> Result<(), String> {
        let track = self.timeline.track(id).ok_or("unknown track")?;
        if track.kind != TrackKind::Audio || !request.has_only_changes() {
            return Err("only the sound effects of audio tracks can be changed".into());
        }
        let mut state = track.state;
        for change in &request.changes {
            shaped(&mut state.effects, change.property, &change.value)?;
        }
        self.edit(vec![EditCommand::SetTrackState { id, state }])
    }

    pub(super) fn describe_sound(&self, clip: &Clip) -> String {
        self.sounding(clip)
            .map_or_else(|_| String::new(), |sound| describe_clip(&sound))
    }
}
