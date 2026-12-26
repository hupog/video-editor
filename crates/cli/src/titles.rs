use crate::{CliError, Services, edit, finish};
use clap::{Args, Subcommand, ValueEnum};
use contracts::{
    ImportedSubtitlesDto, JobOutcome, MotionDto, MotionKindDto, ReadyGraphicDto, ServiceError,
    ShapeDto, ShapeKindDto, SubtitleFormatDto, SubtitleOutputDto, TICKS_PER_SECOND,
    TimelineCommandDto,
};
use std::io::Write;
use uuid::Uuid;

const PER_MILLI: i64 = TICKS_PER_SECOND / 1000;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Subtitles {
    Video,
    Srt,
    Vtt,
    VideoAndSrt,
    VideoAndVtt,
}

impl From<Subtitles> for SubtitleOutputDto {
    fn from(chosen: Subtitles) -> Self {
        match chosen {
            Subtitles::Video => Self::InVideo,
            Subtitles::Srt => Self::Apart(SubtitleFormatDto::Srt),
            Subtitles::Vtt => Self::Apart(SubtitleFormatDto::Vtt),
            Subtitles::VideoAndSrt => Self::Both(SubtitleFormatDto::Srt),
            Subtitles::VideoAndVtt => Self::Both(SubtitleFormatDto::Vtt),
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Figure {
    Rectangle,
    Ellipse,
    Line,
    Arrow,
}

impl Figure {
    fn placed(self, moment: Moment, length: i64) -> TimelineCommandDto {
        let shape = ShapeDto::new(match self {
            Self::Rectangle => ShapeKindDto::Rectangle,
            Self::Ellipse => ShapeKindDto::Ellipse,
            Self::Line => ShapeKindDto::Line,
            Self::Arrow => ShapeKindDto::Arrow,
        });
        TimelineCommandDto::PlaceShape {
            shape,
            at_ticks: moment.at * PER_MILLI,
            duration_ticks: length * PER_MILLI,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Movement {
    None,
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Typewriter,
    WordByWord,
    Pop,
    Zoom,
}

impl Movement {
    fn motion(self) -> Option<MotionDto> {
        let kind = match self {
            Self::None => return None,
            Self::Fade => MotionKindDto::Fade,
            Self::SlideLeft => MotionKindDto::SlideLeft,
            Self::SlideRight => MotionKindDto::SlideRight,
            Self::SlideUp => MotionKindDto::SlideUp,
            Self::SlideDown => MotionKindDto::SlideDown,
            Self::Typewriter => MotionKindDto::Typewriter,
            Self::WordByWord => MotionKindDto::WordByWord,
            Self::Pop => MotionKindDto::Pop,
            Self::Zoom => MotionKindDto::Zoom,
        };
        Some(MotionDto {
            kind,
            duration_ticks: kind.usual_ticks(),
        })
    }
}

#[derive(Clone, Copy, Debug, Args)]
pub struct Moment {
    #[arg(long, default_value_t = 0, help = "Punto del timeline en milisegundos")]
    at: i64,
}

#[derive(Debug, Subcommand)]
pub enum TitleAction {
    #[command(about = "Presenta a una persona con su nombre y su cargo")]
    LowerThird {
        project: Uuid,
        name: String,
        #[arg(default_value = "")]
        role: String,
        #[command(flatten)]
        moment: Moment,
    },
    #[command(about = "Hace subir los créditos por la pantalla; cada argumento es una línea")]
    Credits {
        project: Uuid,
        #[arg(required = true)]
        lines: Vec<String>,
        #[command(flatten)]
        moment: Moment,
    },
    #[command(about = "Pone un número que sube o baja solo")]
    Counter {
        project: Uuid,
        #[arg(allow_negative_numbers = true)]
        from: i32,
        #[arg(allow_negative_numbers = true)]
        to: i32,
        #[command(flatten)]
        moment: Moment,
    },
    #[command(about = "Pone una barra que se llena a lo largo del vídeo")]
    Progress { project: Uuid },
    #[command(about = "Dibuja una forma")]
    Shape {
        project: Uuid,
        figure: Figure,
        #[command(flatten)]
        moment: Moment,
        #[arg(long, default_value_t = 5000, help = "Duración en milisegundos")]
        length: i64,
    },
    #[command(about = "Anima la entrada y la salida de un título, un subtítulo o una forma")]
    Motion {
        project: Uuid,
        clip: Uuid,
        #[arg(long, value_enum, default_value_t = Movement::None)]
        entrance: Movement,
        #[arg(long, value_enum, default_value_t = Movement::None)]
        exit: Movement,
        #[arg(long, help = "Cambia todos los clips de su pista")]
        all: bool,
    },
    #[command(about = "Trae los subtítulos de un archivo SRT o VTT y sustituye los que haya")]
    Import { project: Uuid, file: String },
    #[command(about = "Guarda los subtítulos en un archivo .srt o .vtt")]
    Export {
        project: Uuid,
        file: String,
        #[arg(
            long,
            help = "Reemplaza el archivo si ya existe; sin esto se le pone un número"
        )]
        replace: bool,
    },
    #[command(about = "Pone una imagen (PNG o WebP) encima del vídeo como pegatina")]
    Sticker {
        project: Uuid,
        file: String,
        #[command(flatten)]
        moment: Moment,
        #[arg(long, default_value_t = 5000, help = "Duración en milisegundos")]
        length: i64,
    },
    #[command(about = "Limita las letras por línea y las líneas de los subtítulos")]
    Limit {
        project: Uuid,
        #[arg(help = "Letras por línea, desde 8; sin este dato no hay límite")]
        letters: Option<u8>,
        #[arg(long, default_value_t = 2)]
        lines: u8,
    },
}

fn imported(found: &ImportedSubtitlesDto, out: &mut (dyn Write + Send)) -> std::io::Result<()> {
    writeln!(out, "{} subtítulos añadidos", found.added)?;
    if found.ignored > 0 {
        writeln!(out, "{} no se pudieron usar", found.ignored)?;
    }
    Ok(())
}

async fn picture<S: Services>(
    services: &S,
    project: Uuid,
    file: String,
    out: &mut (dyn Write + Send),
) -> Result<Uuid, CliError> {
    let job = services.import(project, vec![file]).await?;
    match finish(services, job, "Importación", out).await? {
        JobOutcome::AssetsImported { assets } if !assets.is_empty() => Ok(assets[0]),
        _ => Err(ServiceError::Cancelled.into()),
    }
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: TitleAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let ready = |graphic, moment: Moment| TimelineCommandDto::PlaceGraphic {
        graphic,
        at_ticks: moment.at * PER_MILLI,
    };
    let (project, command) = match action {
        TitleAction::LowerThird {
            project,
            name,
            role,
            moment,
        } => (
            project,
            ready(ReadyGraphicDto::LowerThird { name, role }, moment),
        ),
        TitleAction::Credits {
            project,
            lines,
            moment,
        } => {
            let text = lines.join("\n");
            (project, ready(ReadyGraphicDto::Credits { text }, moment))
        }
        TitleAction::Counter {
            project,
            from,
            to,
            moment,
        } => (
            project,
            ready(ReadyGraphicDto::Counter { from, to }, moment),
        ),
        TitleAction::Progress { project } => {
            let start = Moment { at: 0 };
            (project, ready(ReadyGraphicDto::ProgressBar, start))
        }
        TitleAction::Shape {
            project,
            figure,
            moment,
            length,
        } => (project, figure.placed(moment, length)),
        TitleAction::Motion {
            project,
            clip,
            entrance,
            exit,
            all,
        } => {
            let command = TimelineCommandDto::SetMotion {
                clip,
                entrance: entrance.motion(),
                exit: exit.motion(),
                whole_track: all,
            };
            (project, command)
        }
        TitleAction::Limit {
            project,
            letters,
            lines,
        } => {
            let command = TimelineCommandDto::FitCaptions {
                line_letters: letters,
                lines,
            };
            (project, command)
        }
        TitleAction::Sticker {
            project,
            file,
            moment,
            length,
        } => {
            let picture = picture(services, project, file, out).await?;
            let place = TimelineCommandDto::PlaceSticker {
                asset: picture,
                at_ticks: moment.at * PER_MILLI,
                duration_ticks: length * PER_MILLI,
            };
            (project, place)
        }
        TitleAction::Import { project, file } => {
            let found = services.import_subtitles(project, file).await?;
            return Ok(imported(&found, out)?);
        }
        TitleAction::Export {
            project,
            file,
            replace,
        } => {
            let file = services.export_subtitles(project, file, replace).await?;
            writeln!(out, "Subtítulos guardados en {file}")?;
            return Ok(());
        }
    };
    edit(services, project, None, vec![command], out).await
}

#[cfg(test)]
mod tests {
    use crate::{Cli, Command, run};
    use clap::Parser;
    use contract_tests::FakeServices;
    use contracts::{SubtitleFormatDto, SubtitleOutputDto, TICKS_PER_SECOND, TimelineService};

    async fn told(services: &FakeServices, arguments: &[&str]) -> String {
        let project = services.project.to_string();
        let given = arguments.iter().map(|argument| match *argument {
            "PROJECT" => project.as_str(),
            other => other,
        });
        let cli = Cli::try_parse_from(std::iter::once("video-editor").chain(given)).unwrap();
        let mut out = Vec::new();
        run(services, cli.command, &mut out).await.unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test]
    async fn an_import_says_what_was_left_out_and_an_export_chooses_where_subtitles_go() {
        let services = FakeServices::default();
        let shown = told(&services, &["title", "import", "PROJECT", "own.srt"]).await;
        assert_eq!(shown, "2 subtítulos añadidos\n1 no se pudieron usar\n");
        told(
            &services,
            &["export", "PROJECT", "a.mp4", "--subtitles", "video-and-vtt"],
        )
        .await;
        told(&services, &["export", "PROJECT", "a.mp4", "--replace"]).await;
        let sent = services.studio.exports.lock().unwrap();
        let wanted = SubtitleOutputDto::Both(SubtitleFormatDto::Vtt);
        assert_eq!(sent[0].subtitles, wanted);
        assert!(!sent[0].settings.replaces_subtitles);
        assert!(sent[1].settings.replaces && sent[1].settings.replaces_subtitles);
    }

    #[tokio::test]
    async fn a_picture_is_imported_and_placed_as_a_sticker() {
        let services = FakeServices::default();
        let line = ["title", "sticker", "PROJECT", "cat.png", "--at", "6000"];
        told(&services, &line).await;
        let timeline = services.snapshot(services.project).await.unwrap();
        let sticker = timeline.tracks[0].clips.last().unwrap();
        assert_eq!(sticker.start_ticks, 6 * TICKS_PER_SECOND);
        assert_eq!(sticker.duration_ticks, 5 * TICKS_PER_SECOND);
    }

    #[test]
    fn a_countdown_accepts_numbers_below_zero() {
        let id = uuid::Uuid::nil().to_string();
        let line = ["video-editor", "title", "counter", &id, "5", "-3"];
        let parsed = Cli::try_parse_from(line).unwrap();
        assert!(matches!(parsed.command, Command::Title { .. }));
    }
}
