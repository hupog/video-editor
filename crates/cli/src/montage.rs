use crate::{CliError, Services, clock, edit, finish, show, ticks};
use clap::{Subcommand, ValueEnum};
use contracts::{
    AttributeGroup, Curve, LimitDto, MontageDto, RatePointDto, ServiceError, TimelineCommandDto,
    TintDto, clip_count,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Settings {
    Picture,
    Color,
    Mask,
    Sound,
    Speed,
    Transition,
    Effects,
    Design,
    Steady,
}

impl From<Settings> for AttributeGroup {
    fn from(settings: Settings) -> Self {
        match settings {
            Settings::Picture => Self::Picture,
            Settings::Color => Self::Color,
            Settings::Mask => Self::Mask,
            Settings::Sound => Self::Sound,
            Settings::Speed => Self::Speed,
            Settings::Transition => Self::Transition,
            Settings::Effects => Self::Effects,
            Settings::Design => Self::Design,
            Settings::Steady => Self::Steady,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Tint {
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl From<Tint> for Option<TintDto> {
    fn from(tint: Tint) -> Self {
        match tint {
            Tint::None => None,
            Tint::Red => Some(TintDto::Red),
            Tint::Orange => Some(TintDto::Orange),
            Tint::Yellow => Some(TintDto::Yellow),
            Tint::Green => Some(TintDto::Green),
            Tint::Teal => Some(TintDto::Teal),
            Tint::Blue => Some(TintDto::Blue),
            Tint::Purple => Some(TintDto::Purple),
            Tint::Pink => Some(TintDto::Pink),
        }
    }
}

fn speed_point(text: &str) -> Result<(i64, f32), String> {
    let wrong =
        || String::from("escribe el punto como milisegundos:porcentaje, por ejemplo 1500:50");
    let (at, percent) = text.split_once(':').ok_or_else(wrong)?;
    let at = at.parse().map_err(|_| wrong())?;
    Ok((at, percent.parse().map_err(|_| wrong())?))
}

#[derive(Debug, Subcommand)]
pub enum MontageAction {
    #[command(about = "Quita lo que hay entre dos puntos y deja el hueco")]
    Lift { from: i64, to: i64 },
    #[command(about = "Quita lo que hay entre dos puntos y cierra el hueco")]
    Extract { from: i64, to: i64 },
    #[command(about = "Cierra todos los huecos, de una pista o de todo")]
    CloseGaps {
        #[arg(long)]
        track: Option<Uuid>,
    },
    #[command(about = "Congela la imagen de un clip en un punto del timeline")]
    Freeze {
        clip: Uuid,
        at: i64,
        #[arg(long, default_value_t = 2000, help = "Milisegundos que dura")]
        length: i64,
    },
    #[command(about = "Reproduce un clip al revés")]
    Backwards { clip: Uuid },
    #[command(about = "Reproduce un clip hacia delante")]
    Forwards { clip: Uuid },
    #[command(about = "Cambia la velocidad de un clip")]
    Speed { clip: Uuid, percent: f32 },
    #[command(about = "Cambia la velocidad a lo largo del clip; sin puntos la quita")]
    Ramp {
        clip: Uuid,
        #[arg(value_parser = speed_point, help = "Milisegundos desde el inicio del clip y velocidad, como 1500:50")]
        points: Vec<(i64, f32)>,
    },
    #[command(about = "Cambia la velocidad para que el clip dure los milisegundos dados")]
    Fit { clip: Uuid, length: i64 },
    #[command(about = "Conserva o no el tono de la voz al cambiar la velocidad")]
    KeepPitch {
        clip: Uuid,
        #[arg(value_parser = clap::value_parser!(bool), action = clap::ArgAction::Set)]
        keep: bool,
    },
    #[command(about = "Corta un clip en cada cambio de plano de su grabación")]
    Scenes { clip: Uuid },
    #[command(about = "Cambia el medio de un clip y conserva sitio, duración y ajustes")]
    Replace {
        clip: Uuid,
        asset: Uuid,
        #[arg(long, default_value_t = 0, help = "Punto del medio en milisegundos")]
        from: i64,
    },
    #[command(about = "Copia los ajustes elegidos de un clip a otros")]
    CopySettings {
        from: Uuid,
        #[arg(required = true)]
        to: Vec<Uuid>,
        #[arg(long = "only", required = true)]
        settings: Vec<Settings>,
    },
    #[command(about = "Devuelve a su valor normal los ajustes elegidos")]
    ClearSettings {
        #[arg(required = true)]
        clips: Vec<Uuid>,
        #[arg(long = "only", required = true)]
        settings: Vec<Settings>,
    },
    #[command(about = "Agrupa clips para moverlos juntos")]
    Group {
        #[arg(required = true, num_args = 2..)]
        clips: Vec<Uuid>,
    },
    #[command(about = "Deshace un grupo")]
    Ungroup {
        #[arg(required = true)]
        clips: Vec<Uuid>,
    },
    #[command(about = "Da nombre y color a un clip")]
    Label {
        clip: Uuid,
        name: String,
        #[arg(long, default_value = "none")]
        color: Tint,
    },
    #[command(about = "Lista los marcadores")]
    Markers,
    #[command(about = "Deja un marcador con nombre, color y nota")]
    Mark {
        at: i64,
        #[arg(default_value = "")]
        name: String,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long, default_value = "none")]
        color: Tint,
    },
    #[command(about = "Pide a la IA un cambio solo en unos clips o entre dos puntos")]
    Refine {
        request: String,
        #[arg(long = "clip", conflicts_with_all = ["from", "to"], required_unless_present = "from")]
        clips: Vec<Uuid>,
        #[arg(long, requires = "to")]
        from: Option<i64>,
        #[arg(long, requires = "from")]
        to: Option<i64>,
    },
    #[command(about = "Lista las versiones guardadas del montaje")]
    Versions,
    #[command(about = "Guarda el montaje actual con un nombre")]
    Save { name: String },
    #[command(about = "Vuelve a una versión guardada; se puede deshacer")]
    Open { version: Uuid },
    #[command(about = "Borra una versión guardada")]
    Forget { version: Uuid },
    #[command(about = "Crea una copia del proyecto")]
    Duplicate { name: String },
}

fn command(action: MontageAction) -> Result<TimelineCommandDto, MontageAction> {
    let range = |from, to, close| MontageDto::ClearRange {
        start_ticks: ticks(from),
        end_ticks: ticks(to),
        close,
    };
    let edit = match action {
        MontageAction::Speed { clip, percent } => {
            return Ok(TimelineCommandDto::SetSpeed { clip, percent });
        }
        MontageAction::Lift { from, to } => range(from, to, false),
        MontageAction::Extract { from, to } => range(from, to, true),
        MontageAction::CloseGaps { track } => MontageDto::CloseGaps { track },
        MontageAction::Freeze { clip, at, length } => MontageDto::Freeze {
            clip,
            at_ticks: ticks(at),
            duration_ticks: ticks(length),
        },
        MontageAction::Backwards { clip } => MontageDto::SetBackward {
            clip,
            backward: true,
        },
        MontageAction::Forwards { clip } => MontageDto::SetBackward {
            clip,
            backward: false,
        },
        MontageAction::Ramp { clip, points } => MontageDto::SetRamp {
            clip,
            points: points
                .into_iter()
                .map(|(at, percent)| RatePointDto {
                    at_ticks: ticks(at),
                    percent,
                    curve: Curve::Smooth,
                })
                .collect(),
        },
        MontageAction::Fit { clip, length } => MontageDto::FitDuration {
            clip,
            duration_ticks: ticks(length),
        },
        MontageAction::KeepPitch { clip, keep } => MontageDto::KeepPitch { clip, keep },
        MontageAction::Replace { clip, asset, from } => MontageDto::Replace {
            clip,
            asset,
            source_start_ticks: ticks(from),
        },
        MontageAction::ClearSettings { clips, settings } => MontageDto::ClearAttributes {
            clips,
            groups: settings.into_iter().map(Into::into).collect(),
        },
        MontageAction::Group { clips } => MontageDto::Group { clips },
        MontageAction::Ungroup { clips } => MontageDto::Ungroup { clips },
        other => return Err(other),
    };
    Ok(edit.into())
}

pub(crate) async fn run<S: Services>(
    services: &S,
    project: Uuid,
    inside: Option<Uuid>,
    action: MontageAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match command(action) {
        Ok(command) => edit(services, project, inside, vec![command], out).await,
        Err(other) => assemble(services, project, inside, other, out).await,
    }
}

async fn assemble<S: Services>(
    services: &S,
    project: Uuid,
    inside: Option<Uuid>,
    action: MontageAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        MontageAction::Scenes { clip } => show(&*services.split_scenes(project, clip).await?, out),
        MontageAction::CopySettings { from, to, settings } => {
            let content = services.copy(project, vec![from]).await?;
            let paste = MontageDto::PasteAttributes {
                content,
                clips: to,
                groups: settings.into_iter().map(Into::into).collect(),
            };
            edit(services, project, inside, vec![paste.into()], out).await
        }
        MontageAction::Label { clip, name, color } => {
            let commands = vec![
                MontageDto::Rename { clip, name }.into(),
                MontageDto::Tint {
                    clips: vec![clip],
                    tint: color.into(),
                }
                .into(),
            ];
            edit(services, project, inside, commands, out).await
        }
        MontageAction::Mark {
            at,
            name,
            note,
            color,
        } => {
            let mark = MontageDto::Mark {
                at_ticks: ticks(at),
                label: name,
                note,
                tint: color.into(),
            };
            edit(services, project, inside, vec![mark.into()], out).await
        }
        MontageAction::Refine {
            request,
            clips,
            from,
            to,
        } => {
            let limit = from
                .zip(to)
                .map_or(LimitDto::Clips(clips), |(from, to)| LimitDto::Range {
                    start_ticks: ticks(from),
                    end_ticks: ticks(to),
                });
            let job = services.refine_within(project, request, limit).await?;
            finish(services, job, "Cambio", out).await?;
            show(&*services.snapshot(project).await?, out)
        }
        other => saved(services, project, inside, other, out).await,
    }
}

async fn saved<S: Services>(
    services: &S,
    project: Uuid,
    inside: Option<Uuid>,
    action: MontageAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        MontageAction::Markers => {
            let whole = services.snapshot(project).await?;
            let opened = inside.and_then(|sequence| whole.opened(sequence));
            for marker in &opened.as_ref().unwrap_or(&whole).markers {
                let at = clock(marker.at_ticks);
                writeln!(
                    out,
                    "{}  {at}  {}  {}",
                    marker.id, marker.label, marker.note
                )?;
            }
        }
        MontageAction::Versions => {
            for version in services.versions(project).await? {
                let length = clock(version.duration_ticks);
                writeln!(
                    out,
                    "{}  {length}  {}  {}",
                    version.id,
                    clip_count(version.clips),
                    version.name
                )?;
            }
        }
        MontageAction::Save { name } => {
            writeln!(out, "{}", services.save_version(project, name).await?.id)?;
        }
        MontageAction::Open { version } => {
            show(&*services.open_version(project, version).await?, out)?;
        }
        MontageAction::Forget { version } => services.forget_version(project, version).await?,
        MontageAction::Duplicate { name } => {
            writeln!(out, "{}", services.duplicate(project, name).await?.id)?;
        }
        _ => {
            return Err(ServiceError::Invalid {
                reason: "unknown action".into(),
            }
            .into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, Command};
    use clap::Parser;

    fn parsed(words: &str) -> Option<MontageAction> {
        let project = Uuid::nil().to_string();
        let clip = Uuid::max().to_string();
        let line = format!("video-editor montage {project} {words}").replace("CLIP", &clip);
        match Cli::try_parse_from(line.split(' ')).ok()?.command {
            Command::Montage { action, .. } => Some(action),
            _ => None,
        }
    }

    #[test]
    fn a_ramp_is_written_as_moments_and_speeds() {
        let action = parsed("ramp CLIP 0:100 1500:50.5").unwrap();
        let Ok(TimelineCommandDto::Montage {
            edit: MontageDto::SetRamp { points, .. },
        }) = command(action)
        else {
            panic!("a ramp is one command");
        };
        assert_eq!(points.len(), 2);
        assert_eq!(points[1].at_ticks, ticks(1500));
        assert!((points[1].percent - 50.5).abs() < 1e-4);
        assert!(parsed("ramp CLIP nada").is_none());
    }

    #[test]
    fn a_limited_change_needs_clips_or_both_ends() {
        assert!(parsed("refine corto --clip CLIP").is_some());
        assert!(parsed("refine corto --from 0 --to 1000").is_some());
        assert!(parsed("refine corto --from 0").is_none());
        assert!(parsed("refine corto").is_none());
    }
}
