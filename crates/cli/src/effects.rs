use crate::{CliError, Services, edit, finish, ticks};
use clap::{Args, Subcommand};
use contracts::{
    BlendDto, Curve, EffectChangeDto, EffectKindDto, EffectParameterDto, JobOutcome, MoveDto,
    ServiceError, SteadyDto, TimelineCommandDto, TransitionDto, TransitionStyle,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Args)]
pub struct Target {
    pub project: Uuid,
    pub clip: Uuid,
    #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
    pub inside: Option<Uuid>,
}

#[derive(Debug, Subcommand)]
pub enum EffectAction {
    #[command(about = "Lista los efectos, transiciones, movimientos y modos de fusión")]
    Kinds,
    #[command(about = "Añade un efecto a un clip")]
    Add {
        #[command(flatten)]
        target: Target,
        #[arg(value_parser = effect)]
        kind: EffectKindDto,
    },
    #[command(about = "Cambia un valor de un efecto que el clip ya tiene")]
    Set {
        #[command(flatten)]
        target: Target,
        #[arg(value_parser = effect)]
        kind: EffectKindDto,
        #[arg(value_parser = parameter)]
        parameter: EffectParameterDto,
        #[arg(allow_negative_numbers = true)]
        value: f32,
    },
    #[command(about = "Quita un efecto de un clip")]
    Remove {
        #[command(flatten)]
        target: Target,
        #[arg(value_parser = effect)]
        kind: EffectKindDto,
    },
    #[command(about = "Elige cómo se mezcla un clip con lo que tiene debajo")]
    Blend {
        #[command(flatten)]
        target: Target,
        #[arg(value_parser = blend)]
        mode: BlendDto,
    },
    #[command(about = "Da a un clip un movimiento preparado")]
    Move {
        #[command(flatten)]
        target: Target,
        #[arg(value_parser = movement)]
        style: MoveDto,
        #[arg(
            long,
            default_value_t = 0,
            help = "Milisegundos desde el inicio del clip"
        )]
        at: i64,
    },
    #[command(about = "Elige la transición con la que entra un clip")]
    Transition {
        #[command(flatten)]
        target: Target,
        #[arg(value_parser = transition)]
        style: TransitionStyle,
        #[arg(long, default_value_t = 500, value_parser = clap::value_parser!(i64).range(1..=10_000), help = "Duración en milisegundos")]
        ms: i64,
    },
    #[command(about = "Quita el temblor de la cámara de un clip de vídeo")]
    Steady {
        #[command(flatten)]
        target: Target,
        #[arg(long, default_value_t = SteadyDto::USUAL_STRENGTH, value_parser = strength, help = "Fuerza de 1 a 100")]
        strength: f32,
        #[arg(long, help = "Deja el clip como estaba")]
        off: bool,
    },
    #[command(about = "Lista los efectos guardados")]
    Saved,
    #[command(about = "Guarda los efectos de un clip con un nombre")]
    Save {
        #[command(flatten)]
        target: Target,
        name: String,
    },
    #[command(about = "Pone en un clip unos efectos guardados")]
    Use {
        #[command(flatten)]
        target: Target,
        name: String,
    },
    #[command(about = "Borra unos efectos guardados")]
    Forget { name: String },
}

fn short(id: &'static str) -> &'static str {
    id.rsplit('.').next().unwrap_or(id)
}

fn moved(style: MoveDto) -> &'static str {
    short(style.option_id()).trim_start_matches("move-")
}

fn unknown(name: &str) -> String {
    format!("«{name}» no existe; mira «effects kinds»")
}

fn effect(name: &str) -> Result<EffectKindDto, String> {
    let mut known = EffectKindDto::ALL.into_iter();
    let found = known.find(|kind| short(kind.option_id()) == name);
    found.ok_or_else(|| unknown(name))
}

fn transition(name: &str) -> Result<TransitionStyle, String> {
    let mut known = TransitionStyle::ALL.into_iter();
    let found = known.find(|style| short(style.option_id()) == name);
    found.ok_or_else(|| unknown(name))
}

fn movement(name: &str) -> Result<MoveDto, String> {
    let mut known = MoveDto::ALL.into_iter();
    let found = known.find(|style| moved(*style) == name);
    found.ok_or_else(|| unknown(name))
}

fn strength(value: &str) -> Result<f32, String> {
    let percent = value.parse().map_err(|_| "escribe un número".to_owned())?;
    if (1.0..=100.0).contains(&percent) {
        Ok(percent)
    } else {
        Err("la fuerza va de 1 a 100".into())
    }
}

async fn steadied<S: Services>(
    services: &S,
    target: Target,
    strength: f32,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let job = services
        .stabilise(target.project, target.clip, strength)
        .await?;
    if let JobOutcome::Stabilised { is_too_shaky: true } =
        finish(services, job, "Estabilización", out).await?
    {
        writeln!(
            out,
            "El clip se mueve demasiado y conserva parte del temblor."
        )?;
    }
    Ok(())
}

fn written(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

fn blend(name: &str) -> Result<BlendDto, String> {
    let mut known = BlendDto::ALL.into_iter();
    let found = known.find(|mode| written(mode.name().english) == name);
    found.ok_or_else(|| unknown(name))
}

fn parameter(name: &str) -> Result<EffectParameterDto, String> {
    let mut known = EffectParameterDto::ALL.into_iter();
    let found = known.find(|known| format!("{known:?}").to_lowercase() == name);
    found.ok_or_else(|| unknown(name))
}

fn kinds(out: &mut (dyn Write + Send)) -> std::io::Result<()> {
    writeln!(out, "Efectos")?;
    for kind in EffectKindDto::ALL {
        writeln!(
            out,
            "  {}  {}",
            short(kind.option_id()),
            kind.name().spanish
        )?;
    }
    writeln!(out, "Transiciones")?;
    for style in TransitionStyle::ALL {
        let name = short(style.option_id());
        writeln!(out, "  {name}  {}", style.name().spanish)?;
    }
    writeln!(out, "Movimientos")?;
    for style in MoveDto::ALL {
        writeln!(out, "  {}  {}", moved(style), style.name().spanish)?;
    }
    writeln!(out, "Modos de fusión")?;
    for mode in BlendDto::ALL {
        let words = mode.name();
        writeln!(out, "  {}  {}", written(words.english), words.spanish)?;
    }
    Ok(())
}

async fn owned<S: Services>(
    services: &S,
    target: Target,
    kind: EffectKindDto,
) -> Result<Uuid, CliError> {
    let timeline = services.snapshot(target.project).await?;
    let nested = timeline.nested.iter().flat_map(|nested| &nested.tracks);
    let clips = timeline
        .tracks
        .iter()
        .chain(nested)
        .flat_map(|track| &track.clips);
    let found = clips
        .filter(|clip| clip.id == target.clip)
        .flat_map(|clip| &clip.effects)
        .find(|effect| effect.kind == kind);
    let missing = || ServiceError::NotFound {
        entity: "effect".into(),
    };
    Ok(found.ok_or_else(missing)?.id)
}

async fn change<S: Services>(
    services: &S,
    action: EffectAction,
) -> Result<(Target, TimelineCommandDto), CliError> {
    let altered = |target: Target, change| {
        let clip = target.clip;
        (target, TimelineCommandDto::ChangeEffects { clip, change })
    };
    Ok(match action {
        EffectAction::Add { target, kind } => altered(target, EffectChangeDto::Add { kind }),
        EffectAction::Set {
            target,
            kind,
            parameter,
            value,
        } => {
            let effect = owned(services, target, kind).await?;
            let change = EffectChangeDto::SetValue {
                effect,
                parameter,
                value,
            };
            altered(target, change)
        }
        EffectAction::Remove { target, kind } => {
            let effect = owned(services, target, kind).await?;
            altered(target, EffectChangeDto::Remove { effect })
        }
        EffectAction::Use { target, name } => {
            let saved = services.effect_presets().await?;
            let found = saved.into_iter().find(|preset| preset.name == name);
            let missing = || ServiceError::NotFound {
                entity: "effects".into(),
            };
            let content = found.ok_or_else(missing)?.content;
            altered(target, EffectChangeDto::Use { content })
        }
        EffectAction::Blend { target, mode } => {
            let clip = target.clip;
            (target, TimelineCommandDto::SetBlend { clip, blend: mode })
        }
        EffectAction::Move { target, style, at } => {
            let (clip, at_ticks) = (target.clip, ticks(at));
            let command = TimelineCommandDto::ApplyMove {
                clip,
                style,
                at_ticks,
            };
            (target, command)
        }
        EffectAction::Transition { target, style, ms } => {
            let command = TimelineCommandDto::SetTransition {
                clip: target.clip,
                transition: Some(TransitionDto {
                    style,
                    duration_ticks: ticks(ms),
                    curve: Curve::Linear,
                }),
            };
            (target, command)
        }
        EffectAction::Steady { target, .. } => {
            let command = TimelineCommandDto::SetSteadiness {
                clip: target.clip,
                strength_percent: None,
            };
            (target, command)
        }
        other => unreachable!("{other:?} does not change a clip"),
    })
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: EffectAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        EffectAction::Kinds => Ok(kinds(out)?),
        EffectAction::Saved => {
            for preset in services.effect_presets().await? {
                let names = preset.kinds.iter().map(|kind| kind.name().spanish);
                let names = names.collect::<Vec<_>>().join(", ");
                writeln!(out, "{}  {names}", preset.name)?;
            }
            Ok(())
        }
        EffectAction::Save { target, name } => {
            let (project, clip) = (target.project, target.clip);
            Ok(services.save_effect_preset(project, clip, name).await?)
        }
        EffectAction::Steady {
            target,
            strength,
            off: false,
        } => steadied(services, target, strength, out).await,
        EffectAction::Forget { name } => Ok(services.forget_effect_preset(name).await?),
        action => {
            let (target, command) = change(services, action).await?;
            edit(services, target.project, target.inside, vec![command], out).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_of_the_list_is_understood() {
        let mut list = Vec::new();
        kinds(&mut list).unwrap();
        let list = String::from_utf8(list).unwrap();
        let names = |title: &str| -> Vec<String> {
            let lines = list.lines().skip_while(|line| *line != title).skip(1);
            let names = lines.take_while(|line| line.starts_with(' '));
            names
                .map(|line| line.split_whitespace().next().unwrap().to_owned())
                .collect()
        };
        assert!(names("Efectos").iter().all(|name| effect(name).is_ok()));
        assert!(
            names("Transiciones")
                .iter()
                .all(|name| transition(name).is_ok())
        );
        assert!(
            names("Movimientos")
                .iter()
                .all(|name| movement(name).is_ok())
        );
        assert!(
            names("Modos de fusión")
                .iter()
                .all(|name| blend(name).is_ok())
        );
        assert_eq!(parameter("amount"), Ok(EffectParameterDto::Amount));
        assert!(effect("nada").is_err());
    }
}
