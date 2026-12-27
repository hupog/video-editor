use crate::{CliError, Services};
use clap::{Subcommand, ValueEnum};
use contracts::{
    Area, LanguageDto, PickedByDto, ServiceError, StartSetDto, ToolOption, ToolViewDto, option,
    options,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Set {
    Basic,
    Social,
    Cinema,
    All,
}

#[derive(Debug, Subcommand)]
pub enum OptionAction {
    #[command(about = "Lista todas las opciones de edición por zonas")]
    List,
    #[command(about = "Muestra qué opciones se ven en un proyecto y por qué")]
    Show { project: Uuid },
    #[command(about = "Elige un conjunto: básico, YouTube y TikTok, cine o todo")]
    Use { project: Uuid, set: Set },
    #[command(about = "Deja opciones a la vista en un proyecto")]
    Pin {
        project: Uuid,
        #[arg(required = true, help = "Identificadores de «options list»")]
        ids: Vec<String>,
    },
    #[command(about = "Quita opciones de la vista; siguen en «Más opciones»")]
    Hide {
        project: Uuid,
        #[arg(required = true, help = "Identificadores de «options list»")]
        ids: Vec<String>,
    },
    #[command(about = "Pide a la IA que elija según el último borrador")]
    Suggest { project: Uuid },
    #[command(about = "Vuelve al conjunto de los proyectos nuevos")]
    Restore { project: Uuid },
    #[command(about = "Elige el conjunto de los proyectos nuevos")]
    Default {
        #[arg(required_unless_present = "like")]
        set: Option<Set>,
        #[arg(
            long,
            conflicts_with = "set",
            help = "Copia las opciones de este proyecto"
        )]
        like: Option<Uuid>,
    },
}

impl From<Set> for StartSetDto {
    fn from(set: Set) -> Self {
        match set {
            Set::Basic => Self::Basic,
            Set::Social => Self::Social,
            Set::Cinema => Self::Cinema,
            Set::All => Self::All,
        }
    }
}

fn known(ids: &[String]) -> Result<Vec<&'static ToolOption>, CliError> {
    ids.iter()
        .map(|id| {
            option(id).ok_or_else(|| {
                CliError::Service(ServiceError::NotFound {
                    entity: format!("option {id}"),
                })
            })
        })
        .collect()
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: OptionAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let (project, view) = match action {
        OptionAction::List => return list(None, out),
        OptionAction::Show { project } => {
            let view = services.tool_view(project).await?;
            return list(Some(&view), out);
        }
        OptionAction::Default { set, like } => return default(services, set, like).await,
        OptionAction::Use { project, set } => {
            (project, ToolViewDto::of(set.into(), PickedByDto::User))
        }
        OptionAction::Suggest { project } => {
            let view = services.suggest_tools(project).await?;
            writeln!(out, "{}", view.explained(LanguageDto::Spanish))?;
            return Ok(());
        }
        OptionAction::Restore { project } => (project, services.tool_defaults().await?.view()),
        OptionAction::Pin { project, ids } => {
            (project, pinned(services, project, &ids, true).await?)
        }
        OptionAction::Hide { project, ids } => {
            (project, pinned(services, project, &ids, false).await?)
        }
    };
    services.save_tool_view(project, view.clone()).await?;
    writeln!(out, "{}", view.explained(LanguageDto::Spanish))?;
    Ok(())
}

async fn pinned<S: Services>(
    services: &S,
    project: Uuid,
    ids: &[String],
    visible: bool,
) -> Result<ToolViewDto, CliError> {
    let chosen = known(ids)?;
    let mut view = services.tool_view(project).await?;
    for option in chosen {
        view.pin(option, visible);
    }
    Ok(view)
}

async fn default<S: Services>(
    services: &S,
    set: Option<Set>,
    like: Option<Uuid>,
) -> Result<(), CliError> {
    let mut defaults = services.tool_defaults().await?;
    if let Some(project) = like {
        defaults.own = Some(services.tool_view(project).await?);
    }
    defaults.uses_own = like.is_some();
    if let Some(set) = set {
        defaults.start = set.into();
    }
    Ok(services.save_tool_defaults(defaults).await?)
}

fn list(view: Option<&ToolViewDto>, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    if let Some(view) = view {
        writeln!(out, "{}", view.explained(LanguageDto::Spanish))?;
    }
    for area in Area::ALL {
        let own: Vec<_> = options()
            .filter(|option| option.area() == Some(area))
            .collect();
        if own.is_empty() {
            continue;
        }
        writeln!(out, "{}", area.name().spanish)?;
        for option in own {
            let mark = match view {
                Some(view) if view.shows(option.id) => "[x] ",
                Some(_) => "[ ] ",
                None => "",
            };
            let (name, purpose) = (option.name.spanish, option.purpose.spanish);
            writeln!(out, "  {mark}{}  {name}: {purpose}", option.id)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract_tests::FakeServices;

    async fn told(services: &FakeServices, action: OptionAction) -> String {
        let mut out = Vec::new();
        run(services, action, &mut out).await.unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test]
    async fn the_options_of_a_project_can_be_listed_and_changed() {
        let services = FakeServices::default();
        let project = services.project;
        let every = told(&services, OptionAction::List).await;
        assert!(every.contains("Montaje\n") && every.contains("  color.lut  LUT: "));
        let set = Set::Basic;
        told(&services, OptionAction::Use { project, set }).await;
        let ids = vec!["color.lut".to_owned()];
        told(&services, OptionAction::Pin { project, ids }).await;
        let ids = vec!["clip.scale".to_owned()];
        let said = told(&services, OptionAction::Hide { project, ids }).await;
        assert!(said.starts_with("Has elegido"));
        let shown = told(&services, OptionAction::Show { project }).await;
        for line in ["[x] color.lut", "[ ] clip.scale", "[ ] effect.mask"] {
            assert!(shown.contains(line), "{line}");
        }
        let like = Some(project);
        told(&services, OptionAction::Default { set: None, like }).await;
        assert!(services.studio.tools.lock().unwrap().defaults.uses_own);
        let ids = vec!["made.up".to_owned()];
        let action = OptionAction::Pin { project, ids };
        assert!(run(&services, action, &mut Vec::new()).await.is_err());
    }
}
