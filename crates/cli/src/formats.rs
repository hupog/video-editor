use crate::{CliError, Services, clock, edit, export, ticks};
use clap::{Args, Subcommand};
use contracts::{
    DynamicRangeDto, ExchangeKindDto, ExchangeReportDto, ExportDto, ExportSettingsDto,
    FileFormatDto, FrameRateDto, ImportEditDto, LanguageDto, QualityDto, ResolutionDto,
    ServiceError, TimelineCommandDto, clip_count,
};
use std::io::Write;
use uuid::Uuid;

fn file_format(name: &str) -> Result<FileFormatDto, String> {
    let known = FileFormatDto::ALL.map(FileFormatDto::slug);
    FileFormatDto::ALL
        .into_iter()
        .find(|format| format.slug() == name)
        .ok_or_else(|| format!("elige uno de estos: {}", known.join(", ")))
}

fn frame_rate(name: &str) -> Result<FrameRateDto, String> {
    let known = FrameRateDto::ALL.map(FrameRateDto::name);
    FrameRateDto::named(name).ok_or_else(|| format!("elige uno de estos: {}", known.join(", ")))
}

fn resolution(name: &str) -> Result<ResolutionDto, String> {
    let known = ResolutionDto::ALL.map(ResolutionDto::name);
    ResolutionDto::ALL
        .into_iter()
        .find(|resolution| resolution.name().eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("elige uno de estos: {}", known.join(", ")))
}

fn dynamic_range(name: &str) -> Result<DynamicRangeDto, String> {
    let known = DynamicRangeDto::ALL.map(DynamicRangeDto::slug);
    DynamicRangeDto::ALL
        .into_iter()
        .find(|range| range.slug() == name)
        .ok_or_else(|| format!("elige uno de estos: {}", known.join(", ")))
}

fn quality(name: &str) -> Result<QualityDto, String> {
    match name {
        "small" => Ok(QualityDto::Small),
        "usual" => Ok(QualityDto::Usual),
        "high" => Ok(QualityDto::High),
        number => number
            .parse()
            .map(|kilobits| QualityDto::BitRate { kilobits })
            .map_err(|_| "elige small, usual, high o un número de kb/s".into()),
    }
}

fn size(text: &str) -> Result<(u32, u32), String> {
    let sides = text.split_once(['x', 'X']);
    sides
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
        .ok_or_else(|| "escribe el tamaño como 1920x804".into())
}

#[derive(Clone, Debug, Default, Args)]
pub struct File {
    #[arg(
        long = "as",
        value_parser = file_format,
        help = "Tipo de archivo; repítelo para sacar varios seguidos («formats» muestra los que funcionan aquí)"
    )]
    pub files: Vec<FileFormatDto>,
    #[arg(long, value_parser = resolution, help = "720p, 1080p, 1440p o 4K")]
    pub size: Option<ResolutionDto>,
    #[arg(long, value_parser = frame_rate, help = "Fotogramas por segundo, de 23.976 a 60")]
    pub fps: Option<FrameRateDto>,
    #[arg(
        long,
        value_parser = dynamic_range,
        help = "Color: sdr (normal), hlg o pq (HDR10); el HDR pide --as h265-10 o un ProRes, y no va con --platform"
    )]
    pub hdr: Option<DynamicRangeDto>,
    #[arg(long, value_parser = quality, help = "small, usual, high o los kb/s")]
    pub quality: Option<QualityDto>,
    #[arg(long, help = "Muestras de sonido por segundo: 44100, 48000 o 96000")]
    pub sample_rate: Option<u32>,
    #[arg(long, help = "Principio de la parte que se exporta, en milisegundos")]
    pub from: Option<i64>,
    #[arg(long, help = "Final de la parte que se exporta, en milisegundos")]
    pub to: Option<i64>,
    #[arg(
        long,
        help = "Reemplaza el vídeo y el archivo de subtítulos de al lado si ya existen; sin esto se les pone un número"
    )]
    pub replace: bool,
}

impl File {
    fn settings(&self, whole: i64) -> ExportSettingsDto {
        let range = (self.from.is_some() || self.to.is_some())
            .then(|| (self.from.map_or(0, ticks), self.to.map_or(whole, ticks)));
        ExportSettingsDto {
            file: FileFormatDto::default(),
            dynamic_range: self.hdr.unwrap_or_default(),
            resolution: self.size,
            frame_rate: self.fps,
            quality: self.quality.unwrap_or_default(),
            sample_rate: self.sample_rate,
            range_ticks: range,
            replaces: self.replace,
            replaces_subtitles: self.replace,
        }
    }
}

pub(crate) async fn deliver<S: Services>(
    services: &S,
    project: Uuid,
    options: ExportDto,
    file: File,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let whole = services.snapshot(project).await?.duration_ticks;
    let settings = file.settings(whole);
    let files = if file.files.is_empty() {
        vec![FileFormatDto::default()]
    } else {
        file.files
    };
    for file in files {
        let settings = ExportSettingsDto { file, ..settings };
        let options = ExportDto {
            settings,
            ..options.clone()
        };
        export(services, project, options, out).await?;
    }
    Ok(())
}

#[derive(Debug, Subcommand)]
pub enum FormatAction {
    #[command(about = "Muestra los tipos de archivo que funcionan en este ordenador")]
    List,
    #[command(about = "Cambia el tamaño del lienzo y los fotogramas por segundo del proyecto")]
    Canvas {
        project: Uuid,
        #[arg(value_parser = size, help = "Ancho y alto, como 1920x804; números pares hasta 8192")]
        size: (u32, u32),
        #[arg(long, value_parser = frame_rate)]
        fps: Option<FrameRateDto>,
    },
    #[command(about = "Guarda el montaje para otro editor (.fcpxml o .edl)")]
    Send {
        project: Uuid,
        output: String,
        #[arg(long, help = "Reemplaza el archivo si ya existe")]
        replace: bool,
    },
    #[command(about = "Trae un montaje de otro editor (.fcpxml o .edl)")]
    Bring {
        project: Uuid,
        file: String,
        #[arg(
            long = "media",
            help = "Carpeta en la que buscar los vídeos; se puede repetir"
        )]
        folders: Vec<String>,
        #[arg(long, value_parser = frame_rate, help = "Fotogramas por segundo de un EDL")]
        fps: Option<FrameRateDto>,
        #[arg(long, help = "Solo dice qué se traería, sin cambiar nada")]
        check: bool,
    },
}

fn told(report: &ExchangeReportDto, out: &mut (dyn Write + Send)) -> std::io::Result<()> {
    writeln!(out, "{}: {}", report.name, clip_count(report.clips))?;
    for media in report.media.iter().filter(|media| !media.found) {
        writeln!(out, "No se encuentra: {}", media.name)?;
    }
    for loss in &report.losses {
        writeln!(out, "Aviso: {}", loss.explained(LanguageDto::Spanish))?;
    }
    Ok(())
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: FormatAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        FormatAction::List => {
            for format in services.export_formats().await? {
                writeln!(
                    out,
                    "{:<14} {}",
                    format.slug(),
                    format.name(LanguageDto::Spanish)
                )?;
            }
        }
        FormatAction::Canvas { project, size, fps } => {
            let command = TimelineCommandDto::SetCanvas {
                width: size.0,
                height: size.1,
                frame_rate: fps,
            };
            edit(services, project, None, vec![command], out).await?;
        }
        FormatAction::Send {
            project,
            output,
            replace,
        } => {
            let extension = output
                .rsplit_once('.')
                .map_or("", |(_, extension)| extension);
            let kind = ExchangeKindDto::ALL
                .into_iter()
                .find(|kind| kind.extension().eq_ignore_ascii_case(extension))
                .ok_or_else(|| ServiceError::Invalid {
                    reason: "the output must end in .fcpxml or .edl".into(),
                })?;
            let report = services.export_edit(project, kind, output, replace).await?;
            writeln!(out, "{}", report.path)?;
            told(&report, out)?;
        }
        FormatAction::Bring {
            project,
            file,
            folders,
            fps,
            check,
        } => {
            let request = ImportEditDto {
                path: file,
                folders,
                frame_rate: fps,
            };
            let report = if check {
                services.check_edit(project, request).await?
            } else {
                services.import_edit(project, request).await?
            };
            told(&report, out)?;
            if !check {
                let length = services.snapshot(project).await?.duration_ticks;
                writeln!(out, "Duración: {}", clock(length))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, run as run_command};
    use clap::Parser;
    use contract_tests::FakeServices;

    async fn typed(services: &FakeServices, words: &str) -> String {
        let command = Cli::try_parse_from(words.split(' ')).unwrap().command;
        let mut out = Vec::new();
        run_command(services, command, &mut out).await.unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test]
    async fn one_order_exports_several_files_with_the_same_settings() {
        let services = FakeServices::default();
        let project = services.project;
        let shown = typed(
            &services,
            &format!(
                "ve export {project} out --as prores-hq --as wav --size 4k --fps 23,976 --quality 40000 --sample-rate 96000 --from 1000 --hdr hlg"
            ),
        )
        .await;
        assert_eq!(shown.matches("Exportación").count(), 2);
        let exports = services.studio.exports.lock().unwrap();
        let files: Vec<_> = exports.iter().map(|made| made.settings.file).collect();
        assert_eq!(files, [FileFormatDto::ProResHq, FileFormatDto::Wav]);
        let settings = exports[0].settings;
        assert_eq!(settings.dynamic_range, DynamicRangeDto::Hlg);
        assert_eq!(settings.resolution, Some(ResolutionDto::Uhd));
        assert_eq!(settings.frame_rate, Some(FrameRateDto::Fps23976));
        assert_eq!(settings.quality, QualityDto::BitRate { kilobits: 40_000 });
        let (from, to) = settings.range_ticks.unwrap();
        assert_eq!(from, ticks(1000));
        assert!(to > from && !settings.replaces);
    }

    #[tokio::test]
    async fn working_formats_and_edits_of_other_editors_are_shown() {
        let services = FakeServices::default();
        let project = services.project;
        let listed = typed(&services, "ve formats list").await;
        assert!(listed.contains("dnxhr-hqx") && !listed.contains("h265-10"));
        let checked = format!("ve formats bring {project} a.fcpxml --check");
        let checked = typed(&services, &checked).await;
        assert!(checked.contains("No se encuentra: toma.mov"), "{checked}");
        assert!(services.studio.edits.lock().unwrap().is_empty());
        let brought = format!("ve formats bring {project} a.fcpxml --media videos");
        let brought = typed(&services, &brought).await;
        assert!(brought.contains("Aviso: 2 transiciones") && !brought.contains("toma.mov"));
        let wrong = format!("ve formats send {project} a.aaf");
        let command = Cli::try_parse_from(wrong.split(' ')).unwrap().command;
        let refused = run_command(&services, command, &mut Vec::new()).await;
        assert!(refused.is_err());
        assert!(Cli::try_parse_from(["ve", "export", "x", "y", "--as", "vhs"]).is_err());
        let project = project.to_string();
        let unknown = ["ve", "export", &project, "y", "--hdr", "dolby"];
        assert!(Cli::try_parse_from(unknown).is_err());
    }
}
