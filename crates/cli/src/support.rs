use crate::{CliError, Services};
use clap::Subcommand;
use contracts::{CleanupDto, LanguageDto, size_label};
use std::io::Write;

#[derive(Debug, Subcommand)]
pub enum SpaceAction {
    #[command(about = "Muestra lo que ocupa cada cosa")]
    Show,
    #[command(about = "Borra las copias ligeras, que se pueden rehacer")]
    Empty,
    #[command(about = "Lista el material de internet que no está en ningún proyecto")]
    Unused {
        #[arg(long, help = "Lo borra; no se puede recuperar")]
        delete: bool,
    },
}

pub(crate) async fn space<S: Services>(
    services: &S,
    action: SpaceAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        SpaceAction::Show => show(services, out).await,
        SpaceAction::Empty => cleaned(services.empty_light_copies().await?, out),
        SpaceAction::Unused { delete } => {
            let unused = services.unused_web_media().await?;
            for file in &unused {
                writeln!(out, "{}  {}", size_label(file.bytes), file.name)?;
            }
            if unused.is_empty() {
                writeln!(out, "Todo está en algún proyecto.")?;
            } else if delete {
                let ids = unused.into_iter().map(|file| file.id).collect();
                cleaned(services.remove_web_media(ids).await?, out)?;
            }
            Ok(())
        }
    }
}

async fn show<S: Services>(services: &S, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    let space = services.space().await?;
    let limit = size_label(space.light_copies_limit);
    for (name, bytes) in [
        ("Copias ligeras", space.light_copies),
        ("Material de internet", space.web_media),
        ("Modelos de voz", space.speech_models),
        ("Proyectos", space.projects),
        ("Registros", space.logs),
    ] {
        writeln!(out, "{name}: {}", size_label(bytes))?;
    }
    writeln!(out, "Límite de copias ligeras: {limit}")?;
    Ok(())
}

fn cleaned(done: CleanupDto, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    match done {
        CleanupDto::Busy => writeln!(
            out,
            "No se ha borrado nada: el editor está abierto. Ciérralo y repite."
        )?,
        CleanupDto::Done { freed_bytes, kept } => {
            writeln!(out, "Espacio liberado: {}", size_label(freed_bytes))?;
            if kept > 0 {
                writeln!(out, "Archivos que se quedan porque se están usando: {kept}")?;
            }
        }
    }
    Ok(())
}

pub(crate) async fn log<S: Services>(
    services: &S,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    for call in services.ai_calls().await? {
        writeln!(out, "{}", call.line(LanguageDto::Spanish))?;
    }
    Ok(())
}

pub(crate) async fn diagnostics<S: Services>(
    services: &S,
    file: Option<String>,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let report = services.diagnostics(LanguageDto::Spanish).await?;
    write!(out, "{report}")?;
    if let Some(file) = file {
        services.save_diagnostics(file, report).await?;
    }
    Ok(())
}
