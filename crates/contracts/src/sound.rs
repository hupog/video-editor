use crate::options::{Words, option};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundEffectsDto {
    pub gate: Option<GateDto>,
    pub equalizer: Option<EqualizerDto>,
    pub de_esser: Option<DeEsserDto>,
    pub compressor: Option<CompressorDto>,
    pub reverb: Option<ReverbDto>,
    pub pan_percent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GateDto {
    pub threshold_db: f32,
    pub release_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BandDto {
    pub hz: f32,
    pub gain_db: f32,
    pub sharpness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqualizerDto {
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub bands: [BandDto; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeEsserDto {
    pub hz: f32,
    pub reduction_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompressorDto {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReverbDto {
    pub seconds: f32,
    pub amount_percent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqualizerPresetDto {
    Flat,
    ClearVoice,
    Phone,
    Warm,
    Bright,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundEffectDto {
    Equalizer,
    Compressor,
    Gate,
    DeEsser,
    Reverb,
    Pan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundValueDto {
    LowCut,
    HighCut,
    BandHz(u8),
    BandGain(u8),
    BandSharpness(u8),
    CompressorThreshold,
    CompressorRatio,
    CompressorAttack,
    CompressorRelease,
    CompressorMakeup,
    GateThreshold,
    GateRelease,
    DeEsserReduction,
    DeEsserHz,
    ReverbLength,
    ReverbAmount,
    Pan,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelsDto {
    pub tracks: Vec<(Uuid, [f32; 2])>,
    pub master: [f32; 2],
    pub overloaded: bool,
}

const fn band(hz: f32, gain_db: f32, sharpness: f32) -> BandDto {
    BandDto {
        hz,
        gain_db,
        sharpness,
    }
}

impl EqualizerPresetDto {
    pub const ALL: [Self; 5] = [
        Self::Flat,
        Self::ClearVoice,
        Self::Phone,
        Self::Warm,
        Self::Bright,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::ClearVoice => "clear-voice",
            Self::Phone => "phone",
            Self::Warm => "warm",
            Self::Bright => "bright",
        }
    }

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::Flat => ("Plano", "Flat"),
            Self::ClearVoice => ("Voz clara", "Clear voice"),
            Self::Phone => ("Teléfono", "Phone"),
            Self::Warm => ("Cálido", "Warm"),
            Self::Bright => ("Brillante", "Bright"),
        };
        Words { spanish, english }
    }

    pub const fn equalizer(self) -> EqualizerDto {
        let (low_cut_hz, high_cut_hz, gains) = match self {
            Self::Flat => (20.0, 20_000.0, [0.0; 3]),
            Self::ClearVoice => (90.0, 20_000.0, [-3.0, 3.0, 2.0]),
            Self::Phone => (300.0, 3400.0, [0.0, 5.0, 0.0]),
            Self::Warm => (40.0, 20_000.0, [3.0, -1.5, -3.0]),
            Self::Bright => (20.0, 20_000.0, [-1.5, 2.0, 5.0]),
        };
        let middle = match self {
            Self::Phone => band(1600.0, gains[1], 0.8),
            _ => band(3000.0, gains[1], 0.9),
        };
        EqualizerDto {
            low_cut_hz,
            high_cut_hz,
            bands: [
                band(250.0, gains[0], 1.0),
                middle,
                band(9000.0, gains[2], 0.7),
            ],
        }
    }
}

impl SoundEffectDto {
    pub const ALL: [Self; 6] = [
        Self::Equalizer,
        Self::Compressor,
        Self::Gate,
        Self::DeEsser,
        Self::Reverb,
        Self::Pan,
    ];

    pub const fn option_id(self) -> &'static str {
        match self {
            Self::Equalizer => "sound.equalizer",
            Self::Compressor => "sound.compressor",
            Self::Gate => "sound.noise-gate",
            Self::DeEsser => "sound.de-esser",
            Self::Reverb => "sound.reverb",
            Self::Pan => "sound.pan",
        }
    }

    pub fn name(self) -> Words {
        option(self.option_id()).map_or(
            Words {
                spanish: "",
                english: "",
            },
            |option| option.name,
        )
    }

    pub fn key(self) -> &'static str {
        self.option_id().trim_start_matches("sound.")
    }

    pub fn values(self) -> impl Iterator<Item = SoundValueDto> {
        SoundValueDto::all().filter(move |value| value.effect() == self)
    }
}

impl SoundValueDto {
    pub fn all() -> impl Iterator<Item = Self> {
        let bands = (0..3).flat_map(|index| {
            [
                Self::BandHz(index),
                Self::BandGain(index),
                Self::BandSharpness(index),
            ]
        });
        let rest = [
            Self::CompressorThreshold,
            Self::CompressorRatio,
            Self::CompressorAttack,
            Self::CompressorRelease,
            Self::CompressorMakeup,
            Self::GateThreshold,
            Self::GateRelease,
            Self::DeEsserReduction,
            Self::DeEsserHz,
            Self::ReverbLength,
            Self::ReverbAmount,
            Self::Pan,
        ];
        [Self::LowCut, Self::HighCut]
            .into_iter()
            .chain(bands)
            .chain(rest)
    }

    pub const fn effect(self) -> SoundEffectDto {
        match self {
            Self::LowCut
            | Self::HighCut
            | Self::BandHz(_)
            | Self::BandGain(_)
            | Self::BandSharpness(_) => SoundEffectDto::Equalizer,
            Self::CompressorThreshold
            | Self::CompressorRatio
            | Self::CompressorAttack
            | Self::CompressorRelease
            | Self::CompressorMakeup => SoundEffectDto::Compressor,
            Self::GateThreshold | Self::GateRelease => SoundEffectDto::Gate,
            Self::DeEsserReduction | Self::DeEsserHz => SoundEffectDto::DeEsser,
            Self::ReverbLength | Self::ReverbAmount => SoundEffectDto::Reverb,
            Self::Pan => SoundEffectDto::Pan,
        }
    }

    pub const fn is_frequency(self) -> bool {
        matches!(
            self,
            Self::LowCut | Self::HighCut | Self::BandHz(_) | Self::DeEsserHz
        )
    }

    pub const fn range(self) -> RangeInclusive<f32> {
        match self {
            Self::LowCut => 20.0..=2000.0,
            Self::HighCut => 1000.0..=20_000.0,
            Self::BandHz(_) => 20.0..=20_000.0,
            Self::BandGain(_) => -24.0..=24.0,
            Self::BandSharpness(_) => 0.3..=6.0,
            Self::CompressorThreshold => -60.0..=0.0,
            Self::CompressorRatio => 1.0..=20.0,
            Self::CompressorAttack => 0.1..=200.0,
            Self::CompressorRelease => 10.0..=1000.0,
            Self::CompressorMakeup | Self::DeEsserReduction => 0.0..=24.0,
            Self::GateThreshold => -80.0..=0.0,
            Self::GateRelease => 20.0..=1000.0,
            Self::DeEsserHz => 3000.0..=12_000.0,
            Self::ReverbLength => 0.1..=5.0,
            Self::ReverbAmount => 0.0..=100.0,
            Self::Pan => -100.0..=100.0,
        }
    }

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::LowCut => ("Corte grave", "Low cut"),
            Self::HighCut => ("Corte agudo", "High cut"),
            Self::BandHz(_) => ("Centro Hz", "Center Hz"),
            Self::BandGain(_) => ("Ganancia dB", "Gain dB"),
            Self::BandSharpness(_) => ("Estrechez", "Sharpness"),
            Self::CompressorThreshold => ("Umbral dB", "Threshold dB"),
            Self::CompressorRatio => ("Relación", "Ratio"),
            Self::CompressorAttack => ("Ataque ms", "Attack ms"),
            Self::CompressorRelease => ("Vuelta ms", "Release ms"),
            Self::CompressorMakeup => ("Subir dB", "Makeup dB"),
            Self::GateThreshold => ("Se abre a dB", "Opens at dB"),
            Self::GateRelease => ("Cierre ms", "Closing ms"),
            Self::DeEsserReduction => ("Bajar dB", "Lower dB"),
            Self::DeEsserHz => ("Zona Hz", "Area Hz"),
            Self::ReverbLength => ("Duración s", "Length s"),
            Self::ReverbAmount => ("Cantidad %", "Amount %"),
            Self::Pan => ("Izq. – Der.", "Left – Right"),
        };
        Words { spanish, english }
    }

    pub fn key(self) -> String {
        match self {
            Self::LowCut => "low-cut".into(),
            Self::HighCut => "high-cut".into(),
            Self::BandHz(index) => format!("band{}-hz", index + 1),
            Self::BandGain(index) => format!("band{}-gain", index + 1),
            Self::BandSharpness(index) => format!("band{}-sharpness", index + 1),
            Self::Pan => "pan".into(),
            other => other.name().english.to_lowercase().replace(' ', "-"),
        }
    }
}

impl SoundEffectsDto {
    pub const fn has(&self, effect: SoundEffectDto) -> bool {
        match effect {
            SoundEffectDto::Equalizer => self.equalizer.is_some(),
            SoundEffectDto::Compressor => self.compressor.is_some(),
            SoundEffectDto::Gate => self.gate.is_some(),
            SoundEffectDto::DeEsser => self.de_esser.is_some(),
            SoundEffectDto::Reverb => self.reverb.is_some(),
            SoundEffectDto::Pan => self.pan_percent != 0.0,
        }
    }

    pub fn is_untouched(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub const fn with(mut self, effect: SoundEffectDto, on: bool) -> Self {
        match effect {
            SoundEffectDto::Equalizer => {
                self.equalizer = if on {
                    Some(EqualizerPresetDto::ClearVoice.equalizer())
                } else {
                    None
                }
            }
            SoundEffectDto::Compressor => {
                self.compressor = if on {
                    Some(CompressorDto {
                        threshold_db: -20.0,
                        ratio: 3.0,
                        attack_ms: 8.0,
                        release_ms: 150.0,
                        makeup_db: 4.0,
                    })
                } else {
                    None
                }
            }
            SoundEffectDto::Gate => {
                self.gate = if on {
                    Some(GateDto {
                        threshold_db: -45.0,
                        release_ms: 200.0,
                    })
                } else {
                    None
                }
            }
            SoundEffectDto::DeEsser => {
                self.de_esser = if on {
                    Some(DeEsserDto {
                        hz: 6500.0,
                        reduction_db: 8.0,
                    })
                } else {
                    None
                }
            }
            SoundEffectDto::Reverb => {
                self.reverb = if on {
                    Some(ReverbDto {
                        seconds: 1.2,
                        amount_percent: 20.0,
                    })
                } else {
                    None
                }
            }
            SoundEffectDto::Pan => self.pan_percent = 0.0,
        }
        self
    }

    fn part(&mut self, value: SoundValueDto) -> Option<&mut f32> {
        let equalizer = self.equalizer.as_mut();
        let compressor = self.compressor.as_mut();
        if let SoundValueDto::BandHz(index)
        | SoundValueDto::BandGain(index)
        | SoundValueDto::BandSharpness(index) = value
        {
            let band = equalizer?.bands.get_mut(usize::from(index))?;
            return Some(match value {
                SoundValueDto::BandHz(_) => &mut band.hz,
                SoundValueDto::BandGain(_) => &mut band.gain_db,
                _ => &mut band.sharpness,
            });
        }
        Some(match value {
            SoundValueDto::LowCut => &mut equalizer?.low_cut_hz,
            SoundValueDto::HighCut => &mut equalizer?.high_cut_hz,
            SoundValueDto::CompressorThreshold => &mut compressor?.threshold_db,
            SoundValueDto::CompressorRatio => &mut compressor?.ratio,
            SoundValueDto::CompressorAttack => &mut compressor?.attack_ms,
            SoundValueDto::CompressorRelease => &mut compressor?.release_ms,
            SoundValueDto::CompressorMakeup => &mut compressor?.makeup_db,
            SoundValueDto::GateThreshold => &mut self.gate.as_mut()?.threshold_db,
            SoundValueDto::GateRelease => &mut self.gate.as_mut()?.release_ms,
            SoundValueDto::DeEsserReduction => &mut self.de_esser.as_mut()?.reduction_db,
            SoundValueDto::DeEsserHz => &mut self.de_esser.as_mut()?.hz,
            SoundValueDto::ReverbLength => &mut self.reverb.as_mut()?.seconds,
            SoundValueDto::ReverbAmount => &mut self.reverb.as_mut()?.amount_percent,
            _ => &mut self.pan_percent,
        })
    }

    pub fn value(mut self, value: SoundValueDto) -> Option<f32> {
        self.part(value).copied()
    }

    pub fn set(&mut self, value: SoundValueDto, to: f32) {
        if !self.has(value.effect()) {
            *self = self.with(value.effect(), true);
        }
        if let Some(part) = self.part(value) {
            *part = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_value_is_read_back_and_starts_inside_its_range() {
        let mut keys = HashSet::new();
        for value in SoundValueDto::all() {
            assert!(keys.insert(value.key()), "{value:?} repeats its key");
            let mut effects = SoundEffectsDto::default().with(value.effect(), true);
            let usual = effects.value(value).unwrap();
            assert!(value.range().contains(&usual), "{value:?}");
            effects.set(value, *value.range().end());
            assert_eq!(effects.value(value), Some(*value.range().end()));
            assert!(effects.with(value.effect(), false).is_untouched());
        }
    }

    #[test]
    fn presets_stay_inside_the_ranges() {
        for preset in EqualizerPresetDto::ALL {
            let effects = SoundEffectsDto {
                equalizer: Some(preset.equalizer()),
                ..SoundEffectsDto::default()
            };
            for value in SoundEffectDto::Equalizer.values() {
                let own = effects.value(value).unwrap();
                assert!(value.range().contains(&own), "{preset:?} {value:?}");
            }
        }
    }
}
