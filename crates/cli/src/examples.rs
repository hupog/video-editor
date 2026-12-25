use crate::{CliError, Services, finish};
use clap::Subcommand;
use contracts::{ExampleDto, LanguageDto};
use std::io::Write;
use uuid::Uuid;

#[derive(Debug, Subcommand)]
pub enum ExampleAction {
    #[command(about = "Lista los vídeos de ejemplo con su estilo")]
    List,
    #[command(about = "Añade un vídeo terminado que te gusta")]
    Add { file: String },
    #[command(about = "Borra un ejemplo")]
    Remove { example: Uuid },
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: ExampleAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        ExampleAction::List => {}
        ExampleAction::Add { file } => {
            let job = services.add_example(file).await?;
            finish(services, job, "Ejemplo", out).await?;
        }
        ExampleAction::Remove { example } => return Ok(services.forget_example(example).await?),
    }
    for example in services.examples().await? {
        describe(&example, out)?;
    }
    Ok(())
}

fn describe(example: &ExampleDto, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    let origin = if example.is_project {
        "exportado"
    } else {
        "añadido"
    };
    writeln!(out, "{}  {} ({origin})", example.id, example.name)?;
    writeln!(out, "  {}", example.measures(LanguageDto::Spanish))?;
    Ok(())
}
