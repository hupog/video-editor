use crate::effects::Target;
use crate::{CliError, Services, edit, show, ticks};
use clap::Subcommand;
use contracts::{
    CameraLogDto, ClipDto, ColorChangeDto, ColorSourceDto, ColorStepDto, ServiceError,
    TimelineCommandDto, TimelineDto,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Debug, Subcommand)]
pub enum ColorAction {
    #[command(about = "Lista los estilos de color preparados y los guardados")]
    Looks,
    #[command(about = "Pone un estilo de color en uno o varios clips")]
    Use {
        project: Uuid,
        name: String,
        #[arg(required = true)]
        clips: Vec<Uuid>,
        #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u8).range(0..=100), help = "Fuerza del estilo, de 0 a 100")]
        strength: u8,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
    },
    #[command(about = "Guarda el color de un clip con un nombre")]
    Save {
        project: Uuid,
        clip: Uuid,
        name: String,
    },
    #[command(about = "Borra un estilo de color guardado")]
    Forget { name: String },
    #[command(about = "Muestra los pasos de color de un clip en JSON")]
    Steps { project: Uuid, clip: Uuid },
    #[command(about = "Cambia los pasos de color de un clip por los de un texto JSON")]
    SetSteps {
        #[command(flatten)]
        target: Target,
        #[arg(help = "Como los muestra «color steps»; basta con los valores que cambian")]
        steps: String,
    },
    #[command(about = "Equilibra los blancos y la luz de un clip con un paso que puedes cambiar")]
    Balance {
        project: Uuid,
        clip: Uuid,
        #[arg(long, default_value_t = -1, help = "Punto del timeline que se mide, en milisegundos; sin él, varios del clip")]
        at: i64,
    },
    #[command(about = "Da a los clips el color de otro clip o de una imagen guardada")]
    Match {
        project: Uuid,
        #[arg(required = true)]
        clips: Vec<Uuid>,
        #[command(flatten)]
        source: Source,
    },
    #[command(about = "Dice con qué curva log se grabaron unos clips")]
    Camera {
        project: Uuid,
        #[arg(value_parser = camera, help = "none, s-log3, c-log3, v-log o d-log")]
        camera: CameraLogDto,
        #[arg(required = true)]
        clips: Vec<Uuid>,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
    },
    #[command(about = "Lista las imágenes guardadas de un proyecto")]
    Stills { project: Uuid },
    #[command(about = "Guarda la imagen de un punto del timeline para comparar o igualar")]
    KeepStill {
        project: Uuid,
        name: String,
        #[arg(help = "Punto del timeline en milisegundos")]
        at: i64,
    },
    #[command(about = "Borra una imagen guardada")]
    ForgetStill { project: Uuid, name: String },
}

#[derive(Clone, Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub struct Source {
    #[arg(long, help = "Clip de referencia")]
    pub like: Option<Uuid>,
    #[arg(long, help = "Imagen guardada de referencia")]
    pub still: Option<String>,
}

fn camera(name: &str) -> Result<CameraLogDto, String> {
    Ok(match name {
        "none" => CameraLogDto::None,
        "s-log3" => CameraLogDto::SLog3,
        "c-log3" => CameraLogDto::CLog3,
        "v-log" => CameraLogDto::VLog,
        "d-log" => CameraLogDto::DLog,
        _ => return Err("usa none, s-log3, c-log3, v-log o d-log".into()),
    })
}

fn missing(entity: &str) -> ServiceError {
    ServiceError::NotFound {
        entity: entity.into(),
    }
}

fn found(timeline: &TimelineDto, clip: Uuid) -> Result<&ClipDto, ServiceError> {
    let nested = timeline.nested.iter().flat_map(|nested| &nested.tracks);
    let tracks = timeline.tracks.iter().chain(nested);
    let mut clips = tracks.flat_map(|track| &track.clips);
    clips
        .find(|own| own.id == clip)
        .ok_or_else(|| missing("clip"))
}

async fn change<S: Services>(
    services: &S,
    (project, inside): (Uuid, Option<Uuid>),
    clips: Vec<Uuid>,
    change: ColorChangeDto,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let command = TimelineCommandDto::ChangeColor { clips, change };
    edit(services, project, inside, vec![command], out).await
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: ColorAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        ColorAction::Looks => {
            for look in services.color_looks().await? {
                let mark = if look.is_own() { "  (tuyo)" } else { "" };
                writeln!(out, "{}{mark}", look.name)?;
            }
        }
        ColorAction::Use {
            project,
            name,
            clips,
            strength,
            inside,
        } => {
            let wanted = name.to_lowercase();
            let mut looks = services.color_looks().await?.into_iter();
            let look = looks.find(|look| look.name.to_lowercase() == wanted);
            let content = look.ok_or_else(|| missing("color look"))?.content;
            let strength = f32::from(strength) / 100.0;
            let used = ColorChangeDto::UseLook { content, strength };
            change(services, (project, inside), clips, used, out).await?;
        }
        ColorAction::Save {
            project,
            clip,
            name,
        } => services.save_color_look(project, clip, name).await?,
        ColorAction::Forget { name } => services.forget_color_look(name).await?,
        ColorAction::Steps { project, clip } => {
            let timeline = services.snapshot(project).await?;
            let steps = serde_json::to_string_pretty(&found(&timeline, clip)?.color_steps);
            writeln!(out, "{}", steps.map_err(std::io::Error::from)?)?;
        }
        ColorAction::SetSteps { target, steps } => {
            let steps: Vec<ColorStepDto> =
                serde_json::from_str(&steps).map_err(|error| ServiceError::Invalid {
                    reason: error.to_string(),
                })?;
            let place = (target.project, target.inside);
            let steps = ColorChangeDto::Steps { steps };
            change(services, place, vec![target.clip], steps, out).await?;
        }
        ColorAction::Balance { project, clip, at } => {
            show(
                &*services.balance_color(project, clip, ticks(at)).await?,
                out,
            )?;
        }
        ColorAction::Match {
            project,
            clips,
            source,
        } => {
            let source = match (source.like, source.still) {
                (Some(clip), _) => ColorSourceDto::Clip(clip),
                (None, still) => ColorSourceDto::Still(still.unwrap_or_default()),
            };
            show(&*services.match_color(project, clips, source).await?, out)?;
        }
        ColorAction::Camera {
            project,
            camera,
            clips,
            inside,
        } => {
            let camera = ColorChangeDto::SetCamera { camera };
            change(services, (project, inside), clips, camera, out).await?;
        }
        ColorAction::Stills { project } => {
            for still in services.stills(project).await? {
                let millis = still.at_ticks / ticks(1);
                writeln!(out, "{}  {millis} ms", still.name)?;
            }
        }
        ColorAction::KeepStill { project, name, at } => {
            services.save_still(project, name, ticks(at)).await?;
        }
        ColorAction::ForgetStill { project, name } => {
            services.forget_still(project, name).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract_tests::FakeServices;
    use contracts::TimelineService;

    async fn said(services: &FakeServices, action: ColorAction) -> Result<String, CliError> {
        let mut out = Vec::new();
        run(services, action, &mut out).await?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[tokio::test]
    async fn steps_are_shown_as_text_that_can_be_given_back() {
        let services = FakeServices::default();
        let project = services.project;
        let timeline = services.snapshot(project).await.unwrap();
        let clip = timeline.tracks[0].clips[0].id;
        let steps = said(&services, ColorAction::Steps { project, clip }).await;
        assert_eq!(steps.unwrap().trim(), "[]");
        let target = Target {
            project,
            clip,
            inside: None,
        };
        let wrong = ColorAction::SetSteps {
            target,
            steps: "{".into(),
        };
        assert!(said(&services, wrong).await.is_err());
        let unknown = ColorAction::Steps {
            project,
            clip: Uuid::nil(),
        };
        assert!(said(&services, unknown).await.is_err());
    }

    #[test]
    fn every_camera_has_a_name_for_the_terminal() {
        let names = ["none", "s-log3", "c-log3", "v-log", "d-log"];
        for (name, log) in names.into_iter().zip(CameraLogDto::ALL) {
            assert_eq!(camera(name), Ok(log));
        }
        assert!(camera("arri").is_err());
    }
}
