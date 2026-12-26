use contracts::{
    BandDto, CompressorDto, DeEsserDto, EqualizerDto, GateDto, LevelsDto, ReverbDto,
    SoundEffectsDto,
};
use domain::{Band, Compressor, DeEsser, Equalizer, Gate, Levels, Reverb, SoundEffects};

const WHOLE: f32 = 100.0;

fn equalizer(equalizer: Equalizer) -> EqualizerDto {
    EqualizerDto {
        low_cut_hz: equalizer.low_cut_hz,
        high_cut_hz: equalizer.high_cut_hz,
        bands: equalizer.bands.map(|band| BandDto {
            hz: band.hz,
            gain_db: band.gain_db,
            sharpness: band.sharpness,
        }),
    }
}

fn equalizer_from(equalizer: EqualizerDto) -> Equalizer {
    Equalizer {
        low_cut_hz: equalizer.low_cut_hz,
        high_cut_hz: equalizer.high_cut_hz,
        bands: equalizer.bands.map(|band| Band {
            hz: band.hz,
            gain_db: band.gain_db,
            sharpness: band.sharpness,
        }),
    }
}

pub(crate) fn effects(effects: &SoundEffects) -> SoundEffectsDto {
    SoundEffectsDto {
        gate: effects.gate.map(|gate| GateDto {
            threshold_db: gate.threshold_db,
            release_ms: gate.release_ms,
        }),
        equalizer: effects.equalizer.map(equalizer),
        de_esser: effects.de_esser.map(|de_esser| DeEsserDto {
            hz: de_esser.hz,
            reduction_db: de_esser.reduction_db,
        }),
        compressor: effects.compressor.map(|compressor| CompressorDto {
            threshold_db: compressor.threshold_db,
            ratio: compressor.ratio,
            attack_ms: compressor.attack_ms,
            release_ms: compressor.release_ms,
            makeup_db: compressor.makeup_db,
        }),
        reverb: effects.reverb.map(|reverb| ReverbDto {
            seconds: reverb.seconds,
            amount_percent: reverb.amount * WHOLE,
        }),
        pan_percent: effects.pan * WHOLE,
    }
}

pub(crate) fn effects_from(effects: &SoundEffectsDto) -> SoundEffects {
    SoundEffects {
        gate: effects.gate.map(|gate| Gate {
            threshold_db: gate.threshold_db,
            release_ms: gate.release_ms,
        }),
        equalizer: effects.equalizer.map(equalizer_from),
        de_esser: effects.de_esser.map(|de_esser| DeEsser {
            hz: de_esser.hz,
            reduction_db: de_esser.reduction_db,
        }),
        compressor: effects.compressor.map(|compressor| Compressor {
            threshold_db: compressor.threshold_db,
            ratio: compressor.ratio,
            attack_ms: compressor.attack_ms,
            release_ms: compressor.release_ms,
            makeup_db: compressor.makeup_db,
        }),
        reverb: effects.reverb.map(|reverb| Reverb {
            seconds: reverb.seconds,
            amount: reverb.amount_percent / WHOLE,
        }),
        pan: effects.pan_percent / WHOLE,
    }
}

pub(crate) fn levels(levels: Levels) -> LevelsDto {
    let tracks = levels.tracks.into_iter();
    LevelsDto {
        tracks: tracks.map(|(id, peak)| (*id.as_uuid(), peak)).collect(),
        master: levels.master,
        overloaded: levels.overloaded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{SoundEffectDto, SoundValueDto};
    use domain::{
        AssetCatalog, Canvas, EditCommand, SequenceId, Timeline, TrackId, TrackKind, TrackState,
        apply,
    };

    fn accepts(wanted: &SoundEffectsDto) -> bool {
        let id = TrackId::generate();
        let commands = [
            EditCommand::AddTrack {
                id,
                kind: TrackKind::Audio,
                name: "A".into(),
                index: 0,
            },
            EditCommand::SetTrackState {
                id,
                state: TrackState {
                    effects: effects_from(wanted),
                    ..TrackState::default()
                },
            },
        ];
        let base = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
        apply(&base, &commands, &AssetCatalog::new()).is_ok()
    }

    #[test]
    fn the_domain_accepts_the_ends_of_every_control_and_nothing_beyond() {
        for value in SoundValueDto::all() {
            let range = value.range();
            for (end, beyond) in [(*range.start(), -1.0), (*range.end(), 1.0)] {
                let mut wanted = SoundEffectsDto::default().with(value.effect(), true);
                wanted.set(value, end);
                assert!(accepts(&wanted), "{value:?} {end}");
                wanted.set(value, end + beyond * end.abs().max(1.0) * 0.1);
                assert!(!accepts(&wanted), "{value:?} beyond {end}");
            }
        }
    }

    #[test]
    fn every_effect_survives_the_way_to_the_domain_and_back() {
        let mut wanted = SoundEffectsDto::default();
        for effect in SoundEffectDto::ALL {
            wanted = wanted.with(effect, true);
        }
        wanted.pan_percent = -50.0;
        assert_eq!(effects(&effects_from(&wanted)), wanted);
    }
}
