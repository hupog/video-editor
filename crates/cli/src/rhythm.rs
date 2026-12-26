use crate::{CliError, Services, clock, show};
use clap::{Args, Subcommand};
use contracts::{FoundPausesDto, PausesDto};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Args)]
#[group(multiple = false)]
pub struct Only {
    #[arg(long, help = "Busca solo muletillas")]
    pub only_fillers: bool,
    #[arg(long, help = "Busca solo silencios largos")]
    pub only_silences: bool,
}

#[derive(Debug, Subcommand)]
pub enum RhythmAction {
    #[command(about = "Muestra el tempo de cada medio con sonido y dónde caen sus golpes")]
    Beats { project: Uuid },
    #[command(about = "Mueve los cortes cercanos hasta un golpe de la música")]
    Cut {
        project: Uuid,
        #[arg(help = "Clips cuyos cortes se mueven; sin ninguno, todos")]
        clips: Vec<Uuid>,
    },
    #[command(about = "Muestra las muletillas y los silencios largos, y con «--apply» los quita")]
    Pauses {
        project: Uuid,
        #[arg(help = "Clips en los que se busca; sin ninguno, todos")]
        clips: Vec<Uuid>,
        #[command(flatten)]
        only: Only,
        #[arg(long, help = "Quita lo encontrado y cierra los huecos")]
        apply: bool,
    },
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: RhythmAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        RhythmAction::Beats { project } => beats(services, project, out).await,
        RhythmAction::Cut { project, clips } => {
            show(&*services.cut_on_beat(project, clips).await?, out)
        }
        RhythmAction::Pauses {
            project,
            clips,
            only,
            apply,
        } => {
            let pauses = PausesDto {
                fillers: !only.only_silences,
                silences: !only.only_fillers,
            };
            let found = services.find_pauses(project, clips.clone(), pauses).await?;
            describe(&found, out)?;
            if !apply || found.cuts.is_empty() {
                return Ok(());
            }
            let cleaned = services.remove_pauses(project, found.revision, clips, pauses);
            show(&*cleaned.await?, out)
        }
    }
}

async fn beats<S: Services>(
    services: &S,
    project: Uuid,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    for asset in services.assets(project).await? {
        if !asset.has_audio {
            continue;
        }
        writeln!(out, "{}  {}", asset.id, asset.path)?;
        let found = services.beats(project, asset.id).await?;
        let Some(tempo) = found.tempo else {
            writeln!(out, "  sin un ritmo claro")?;
            continue;
        };
        let at: Vec<_> = found.at_ticks.iter().map(|at| clock(*at)).collect();
        writeln!(
            out,
            "  {tempo:.1} BPM, {} golpes: {}",
            at.len(),
            at.join(" ")
        )?;
    }
    Ok(())
}

fn describe(found: &FoundPausesDto, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    for cut in &found.cuts {
        let mut names = cut.fillers.clone();
        names.extend(cut.silence.then(|| "silencio".into()));
        let end = cut.at_ticks + cut.duration_ticks;
        writeln!(
            out,
            "  {} - {}  {}",
            clock(cut.at_ticks),
            clock(end),
            names.join(", ")
        )?;
    }
    writeln!(
        out,
        "Muletillas: {}. Silencios largos: {}. En total, {}",
        found.fillers(),
        found.silences(),
        clock(found.duration_ticks())
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract_tests::FakeServices;

    async fn said(services: &FakeServices, apply: bool, only: Only) -> String {
        let action = RhythmAction::Pauses {
            project: services.project,
            clips: Vec::new(),
            only,
            apply,
        };
        let mut out = Vec::new();
        run(services, action, &mut out).await.unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test]
    async fn pauses_are_listed_and_only_removed_when_asked() {
        let services = FakeServices::default();
        let both = said(&services, false, Only::default()).await;
        assert!(both.contains("00:01.000 - 00:01.500  eh"), "{both}");
        assert!(
            both.contains("Muletillas: 1. Silencios largos: 1."),
            "{both}"
        );
        assert_eq!(services.studio.cleaned.lock().unwrap().len(), 0);
        let only = Only {
            only_fillers: true,
            only_silences: false,
        };
        let fillers = said(&services, true, only).await;
        assert!(fillers.contains("Silencios largos: 0."), "{fillers}");
        let pauses = PausesDto {
            fillers: true,
            silences: false,
        };
        assert_eq!(*services.studio.cleaned.lock().unwrap(), [(0, pauses)]);
    }
}
