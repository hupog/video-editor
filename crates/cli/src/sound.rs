use crate::{CliError, Services, edit};
use clap::{Args, Subcommand};
use contracts::{
    EqualizerPresetDto, ServiceError, SoundEffectDto, SoundEffectsDto, SoundValueDto,
    TimelineCommandDto, TimelineDto, VolumeDto,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Args)]
pub struct Sounding {
    pub project: Uuid,
    #[arg(help = "Clip de audio o pista de audio")]
    pub place: Uuid,
    #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
    pub inside: Option<Uuid>,
}

#[derive(Debug, Subcommand)]
pub enum SoundAction {
    #[command(about = "Lista los efectos, sus valores y los ajustes del ecualizador")]
    Kinds,
    #[command(about = "Activa un efecto con sus valores habituales")]
    On {
        #[command(flatten)]
        target: Sounding,
        #[arg(value_parser = effect)]
        effect: SoundEffectDto,
    },
    #[command(about = "Quita un efecto")]
    Off {
        #[command(flatten)]
        target: Sounding,
        #[arg(value_parser = effect)]
        effect: SoundEffectDto,
    },
    #[command(about = "Cambia un valor de un efecto y lo activa si hace falta")]
    Set {
        #[command(flatten)]
        target: Sounding,
        #[arg(value_parser = effect)]
        effect: SoundEffectDto,
        value: String,
        #[arg(allow_negative_numbers = true)]
        amount: f32,
    },
    #[command(about = "Pone un ajuste preparado del ecualizador")]
    Preset {
        #[command(flatten)]
        target: Sounding,
        #[arg(value_parser = preset)]
        preset: EqualizerPresetDto,
    },
}

fn unknown(name: &str) -> String {
    format!("«{name}» no existe; mira «sound kinds»")
}

fn effect(name: &str) -> Result<SoundEffectDto, String> {
    let mut known = SoundEffectDto::ALL.into_iter();
    let found = known.find(|effect| effect.key() == name);
    found.ok_or_else(|| unknown(name))
}

fn preset(name: &str) -> Result<EqualizerPresetDto, String> {
    let mut known = EqualizerPresetDto::ALL.into_iter();
    let found = known.find(|preset| preset.key() == name);
    found.ok_or_else(|| unknown(name))
}

fn value(effect: SoundEffectDto, name: &str) -> Result<SoundValueDto, ServiceError> {
    let found = effect.values().find(|value| value.key() == name);
    found.ok_or_else(|| ServiceError::Invalid {
        reason: unknown(name),
    })
}

fn kinds(out: &mut (dyn Write + Send)) -> std::io::Result<()> {
    for effect in SoundEffectDto::ALL {
        writeln!(out, "{}  {}", effect.key(), effect.name().spanish)?;
        for value in effect.values() {
            let (range, name) = (value.range(), value.name().spanish);
            let (least, most) = (range.start(), range.end());
            writeln!(out, "  {}  {name}, de {least} a {most}", value.key())?;
        }
    }
    writeln!(out, "Ajustes del ecualizador")?;
    for preset in EqualizerPresetDto::ALL {
        writeln!(out, "  {}  {}", preset.key(), preset.name().spanish)?;
    }
    Ok(())
}

fn on_track(
    timeline: &TimelineDto,
    place: Uuid,
    change: impl FnOnce(SoundEffectsDto) -> SoundEffectsDto,
) -> Option<TimelineCommandDto> {
    let nested = timeline.nested.iter().flat_map(|nested| &nested.tracks);
    let mut tracks = timeline.tracks.iter().chain(nested);
    let mut track = tracks.find(|track| track.id == place)?.clone();
    track.effects = change(track.effects);
    Some(track.command())
}

fn on_clip(timeline: &TimelineDto, place: Uuid) -> Option<VolumeDto> {
    let nested = timeline.nested.iter().flat_map(|nested| &nested.tracks);
    let tracks = timeline.tracks.iter().chain(nested);
    let mut clips = tracks.flat_map(|track| &track.clips);
    clips.find(|clip| clip.id == place).map(|clip| clip.volume)
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: SoundAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let (target, change): (
        _,
        Box<dyn FnOnce(SoundEffectsDto) -> SoundEffectsDto + Send>,
    ) = match action {
        SoundAction::Kinds => return Ok(kinds(out)?),
        SoundAction::On { target, effect } => (target, Box::new(move |own| own.with(effect, true))),
        SoundAction::Off { target, effect } => {
            (target, Box::new(move |own| own.with(effect, false)))
        }
        SoundAction::Set {
            target,
            effect,
            value: name,
            amount,
        } => {
            let value = value(effect, &name)?;
            let set = move |mut own: SoundEffectsDto| {
                own.set(value, amount);
                own
            };
            (target, Box::new(set))
        }
        SoundAction::Preset { target, preset } => {
            let equalizer = Some(preset.equalizer());
            let set = move |own| SoundEffectsDto { equalizer, ..own };
            (target, Box::new(set))
        }
    };
    let timeline = services.snapshot(target.project).await?;
    let command = if let Some(volume) = on_clip(&timeline, target.place) {
        TimelineCommandDto::SetVolume {
            clip: target.place,
            volume: VolumeDto {
                effects: change(volume.effects),
                ..volume
            },
        }
    } else {
        on_track(&timeline, target.place, change).ok_or_else(|| ServiceError::NotFound {
            entity: "clip".into(),
        })?
    };
    edit(services, target.project, target.inside, vec![command], out).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_of_the_list_is_understood() {
        let mut list = Vec::new();
        kinds(&mut list).unwrap();
        let list = String::from_utf8(list).unwrap();
        let (effects, presets) = list.split_once("Ajustes del ecualizador\n").unwrap();
        let mut current = None;
        for line in effects.lines() {
            let name = line.split_whitespace().next().unwrap();
            if line.starts_with(' ') {
                assert!(value(current.unwrap(), name).is_ok(), "{name}");
            } else {
                current = Some(effect(name).unwrap());
            }
        }
        let names = presets
            .lines()
            .filter_map(|line| line.split_whitespace().next());
        assert_eq!(names.filter(|name| preset(name).is_ok()).count(), 5);
        assert!(value(SoundEffectDto::Pan, "low-cut").is_err());
    }
}
