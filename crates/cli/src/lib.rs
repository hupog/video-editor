mod brand;
mod color;
mod effects;
mod examples;
mod formats;
mod messages;
mod montage;
mod options;
mod publishing;
mod rhythm;
mod sound;
mod support;
mod titles;
mod web;

pub use brand::BrandAction;
use clap::{Args, Parser, Subcommand, ValueEnum};
pub use color::{ColorAction, Source};
use contracts::{
    AiConnectionDto, AiEditService, AiModelDto, AiRequestDto, AnalysisService, BrandService,
    BriefDto, ClipKind, ColorService, EditorialProfileDto, EffectPresetService, ExampleChoiceDto,
    ExampleService, ExchangeService, ExportDto, ExportService, ExportSettingsDto, FormatDto, JobId,
    JobOutcome, JobService, JobState, LanguageDto, MediaLibraryService, MontageService,
    PostService, ProjectService, RhythmService, ServiceError, SettingsService, SubtitleOutputDto,
    SubtitleService, SupportService, TICKS_PER_SECOND, TimelineCommandDto, TimelineDto,
    TimelineService, ToolboxService, TrackDto, VoiceService, WebMediaService,
};
pub use effects::{EffectAction, Target};
pub use examples::ExampleAction;
pub use formats::{File, FormatAction};
use futures_util::StreamExt;
pub use montage::MontageAction;
pub use options::OptionAction;
pub use publishing::{Opinion, Platform, PostAction, PostLanguage};
pub use rhythm::{Only, RhythmAction};
pub use sound::{SoundAction, Sounding};
use std::io::Write;
use std::time::Instant;
pub use support::SpaceAction;
use thiserror::Error;
pub use titles::{Figure, Movement, Subtitles, TitleAction};
use uuid::Uuid;

pub trait Services:
    ProjectService
    + MediaLibraryService
    + AnalysisService
    + AiEditService
    + TimelineService
    + MontageService
    + ExportService
    + JobService
    + SettingsService
    + WebMediaService
    + VoiceService
    + ExampleService
    + ToolboxService
    + RhythmService
    + SupportService
    + BrandService
    + PostService
    + EffectPresetService
    + ColorService
    + ExchangeService
    + SubtitleService
{
}

impl<T> Services for T where
    T: ProjectService
        + MediaLibraryService
        + AnalysisService
        + AiEditService
        + TimelineService
        + MontageService
        + ExportService
        + JobService
        + SettingsService
        + WebMediaService
        + VoiceService
        + ExampleService
        + ToolboxService
        + RhythmService
        + SupportService
        + BrandService
        + PostService
        + EffectPresetService
        + ColorService
        + ExchangeService
        + SubtitleService
{
}

#[derive(Debug, Error)]
pub enum CliError {
    #[error("{}", messages::explain(.0))]
    Service(#[from] ServiceError),
    #[error(
        "al desanidar se pierden estos ajustes del clip: {0}. Repite la orden con --drop-changes para seguir"
    )]
    LosesChanges(String),
    #[error("no se pudo escribir el resultado")]
    Output(#[from] std::io::Error),
}

#[derive(Debug, Parser)]
#[command(
    name = "video-editor",
    about = "Editor de vídeo asistido por IA",
    version
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Clone, Debug, Args)]
pub struct Brief {
    #[arg(long, help = "Qué vídeo quieres")]
    pub brief: String,
    #[command(flatten)]
    pub limits: Limits,
    #[command(flatten)]
    pub example: Model,
}

#[derive(Clone, Copy, Debug, Default, Args)]
#[group(multiple = false)]
pub struct Model {
    #[arg(long, help = "Hazlo como este ejemplo («examples list»)")]
    pub like: Option<Uuid>,
    #[arg(long, help = "No usa tus vídeos parecidos como ejemplo")]
    pub no_examples: bool,
}

#[derive(Clone, Copy, Debug, Args)]
pub struct Limits {
    #[arg(long, default_value_t = 20, help = "Duración mínima en segundos")]
    pub min: u32,
    #[arg(long, default_value_t = 40, help = "Duración máxima en segundos")]
    pub max: u32,
}

impl From<Brief> for BriefDto {
    fn from(brief: Brief) -> Self {
        Self {
            text: brief.brief,
            min_seconds: brief.limits.min,
            max_seconds: brief.limits.max,
            example: match (brief.example.like, brief.example.no_examples) {
                (Some(example), _) => ExampleChoiceDto::Like(example),
                (None, true) => ExampleChoiceDto::None,
                (None, false) => ExampleChoiceDto::Similar,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Connection {
    Local,
    ClaudePlan,
    ChatgptPlan,
    ClaudeKey,
}

impl From<Connection> for AiConnectionDto {
    fn from(connection: Connection) -> Self {
        match connection {
            Connection::Local => Self::Local,
            Connection::ClaudePlan => Self::ClaudePlan,
            Connection::ChatgptPlan => Self::ChatGptPlan,
            Connection::ClaudeKey => Self::ClaudeKey,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Task {
    Drafts,
    Changes,
    #[value(
        help = "Título, descripción y hashtags; sin elegir, usa la de los borradores con un modelo más ligero"
    )]
    Posts,
    All,
}

#[derive(Debug, Subcommand)]
pub enum AiAction {
    #[command(about = "Muestra la IA elegida para cada tarea")]
    Show,
    #[command(about = "Elige la IA de una tarea")]
    Set {
        task: Task,
        connection: Connection,
        model: String,
    },
    #[command(about = "Deja una tarea sin IA")]
    Off { task: Task },
    #[command(about = "Lista los modelos de una conexión")]
    Models { connection: Connection },
    #[command(about = "Lista las últimas llamadas a la IA, sin sus textos")]
    Log,
    #[command(about = "Prueba una conexión sin enviar nada de tus vídeos")]
    Test {
        connection: Connection,
        model: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(about = "Hace todo: crea, importa, analiza, genera y exporta")]
    Make {
        #[arg(required = true, help = "Vídeos de origen")]
        files: Vec<String>,
        #[command(flatten)]
        brief: Brief,
        #[arg(long, help = "MP4 de salida")]
        output: String,
        #[arg(long, default_value = "Sin título")]
        name: String,
    },
    #[command(about = "Crea un proyecto")]
    New { name: String },
    #[command(about = "Lista los proyectos")]
    List,
    #[command(about = "Importa y analiza vídeos")]
    Import {
        project: Uuid,
        #[arg(required = true)]
        files: Vec<String>,
    },
    #[command(about = "Muestra la transcripción")]
    Transcript { project: Uuid },
    #[command(about = "Genera un borrador con IA")]
    Draft {
        project: Uuid,
        #[command(flatten)]
        brief: Brief,
    },
    #[command(about = "Muestra lo que se enviaría a la IA")]
    Preview {
        project: Uuid,
        #[command(flatten)]
        brief: Brief,
    },
    #[command(about = "Pide un cambio sobre el montaje actual")]
    Refine { project: Uuid, request: String },
    #[command(about = "Escribe con IA el guion de una voz en off y el prompt para tu IA de voz")]
    Script {
        project: Uuid,
        #[arg(help = "Qué vídeo quieres")]
        text: String,
        #[command(flatten)]
        limits: Limits,
    },
    #[command(about = "Añade una voz grabada, con subtítulos, y baja el resto del sonido")]
    Voice {
        project: Uuid,
        file: String,
        #[arg(long, default_value_t = 0, help = "Punto del timeline en milisegundos")]
        at: i64,
    },
    #[command(about = "Muestra el timeline")]
    Show { project: Uuid },
    #[command(about = "Corta un clip en un punto, en milisegundos del timeline")]
    Split {
        project: Uuid,
        clip: Uuid,
        at: i64,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
    },
    #[command(about = "Sincroniza por el sonido varias grabaciones de la misma escena")]
    Multicam {
        project: Uuid,
        #[arg(required = true, num_args = 2.., help = "Identificadores que muestra «transcript»")]
        recordings: Vec<Uuid>,
    },
    #[command(about = "Borra clips y cierra el hueco")]
    Remove {
        project: Uuid,
        #[arg(required = true)]
        clips: Vec<Uuid>,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
    },
    #[command(about = "Anida varios clips en uno solo")]
    Nest {
        project: Uuid,
        #[arg(required = true)]
        clips: Vec<Uuid>,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
    },
    #[command(about = "Devuelve al timeline los clips de un clip anidado")]
    Unnest {
        project: Uuid,
        clip: Uuid,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
        #[arg(long, help = "Desanida aunque se pierdan los ajustes del clip")]
        drop_changes: bool,
    },
    #[command(about = "Edición profesional: huecos, velocidad, ajustes, marcadores y versiones")]
    Montage {
        project: Uuid,
        #[arg(long, help = "Conjunto anidado en el que se hace el cambio")]
        inside: Option<Uuid>,
        #[command(subcommand)]
        action: MontageAction,
    },
    #[command(about = "Deshace el último cambio")]
    Undo { project: Uuid },
    #[command(about = "Rehace el último cambio")]
    Redo { project: Uuid },
    #[command(about = "Exporta el vídeo")]
    Export {
        project: Uuid,
        output: String,
        #[arg(long = "format", value_parser = ["9x16", "1x1", "16x9"])]
        formats: Vec<String>,
        #[arg(long, help = "Deja el volumen como está en el montaje")]
        keep_loudness: bool,
        #[arg(
            long,
            value_enum,
            help = "Ajusta el vídeo a una plataforma; con --format se cambia solo el formato"
        )]
        platform: Option<Platform>,
        #[arg(
            long,
            value_enum,
            default_value_t = Subtitles::Video,
            help = "Dónde van los subtítulos: en el vídeo, en un archivo aparte o en los dos"
        )]
        subtitles: Subtitles,
        #[command(flatten)]
        file: formats::File,
    },
    #[command(about = "Formatos de archivo, lienzo e intercambio con otros editores")]
    Formats {
        #[command(subcommand)]
        action: formats::FormatAction,
    },
    #[command(
        about = "Di si te gusta el último vídeo exportado de un proyecto, para que la IA aprenda"
    )]
    Rate { project: Uuid, opinion: Opinion },
    #[command(about = "Añade rótulos, formas y créditos, y trae o guarda subtítulos")]
    Title {
        #[command(subcommand)]
        action: TitleAction,
    },
    #[command(about = "Texto para publicar: título, descripción y hashtags")]
    Post {
        #[command(subcommand)]
        action: PostAction,
    },
    #[command(about = "Busca material libre en internet")]
    WebSearch(web::Search),
    #[command(about = "Repite una búsqueda y añade al proyecto el resultado con ese número")]
    WebAdd {
        project: Uuid,
        number: usize,
        #[command(flatten)]
        search: web::Search,
    },
    #[command(about = "Muestra los créditos del material de internet que usa el vídeo")]
    Credits { project: Uuid },
    #[command(about = "Guarda el perfil editorial")]
    Profile {
        #[arg(long)]
        content: Vec<String>,
        #[arg(long)]
        audience: Vec<String>,
        #[arg(long)]
        goal: Vec<String>,
        #[arg(long)]
        context: Vec<String>,
        #[arg(long)]
        tone: Vec<String>,
        #[arg(long, default_value = "")]
        notes: String,
    },
    #[command(about = "Elige o prueba la IA de cada tarea")]
    Ai {
        #[command(subcommand)]
        action: AiAction,
    },
    #[command(about = "Gestiona los vídeos que sirven de ejemplo a la IA")]
    Examples {
        #[command(subcommand)]
        action: ExampleAction,
    },
    #[command(about = "Elige qué opciones de edición se ven en cada proyecto")]
    Options {
        #[command(subcommand)]
        action: OptionAction,
    },
    #[command(about = "Trabaja con el ritmo de la música, las muletillas y los silencios")]
    Rhythm {
        #[command(subcommand)]
        action: RhythmAction,
    },
    #[command(about = "Gestiona el kit de marca y lo pone o quita en un proyecto")]
    Brand {
        #[command(subcommand)]
        action: BrandAction,
    },
    #[command(about = "Cambia los efectos, la transición, la fusión y el movimiento de un clip")]
    Effects {
        #[command(subcommand)]
        action: EffectAction,
    },
    #[command(about = "Cambia los efectos de sonido de un clip o de una pista de audio")]
    Sound {
        #[command(subcommand)]
        action: SoundAction,
    },
    #[command(about = "Cambia, iguala, guarda y copia el color de los clips")]
    Color {
        #[command(subcommand)]
        action: ColorAction,
    },
    #[command(
        about = "Permite o prohíbe enviar textos y números a la IA en la nube: petición, perfil, transcripciones y resumen de vídeos de ejemplo"
    )]
    Consent {
        #[arg(value_parser = clap::value_parser!(bool), action = clap::ArgAction::Set)]
        allow: bool,
    },
    #[command(about = "Muestra y libera el espacio que ocupa la aplicación")]
    Space {
        #[command(subcommand)]
        action: SpaceAction,
    },
    #[command(about = "Muestra los datos para buscar un fallo; con un archivo, además los guarda")]
    Diagnostics { file: Option<String> },
}

#[expect(clippy::too_many_lines, reason = "each command has one short arm")]
pub async fn run<S: Services>(
    services: &S,
    command: Command,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match command {
        Command::Make {
            files,
            brief,
            output,
            name,
        } => make(services, name, files, brief.into(), output, out).await?,
        Command::New { name } => create(services, name, out).await?,
        Command::List => {
            for project in services.list().await? {
                writeln!(out, "{}  {}", project.id, project.name)?;
            }
        }
        Command::Import { project, files } => import(services, project, files, out).await?,
        Command::Transcript { project } => transcript(services, project, out).await?,
        Command::Draft { project, brief } => {
            let job = services.generate_draft(project, brief.into()).await?;
            finish(services, job, "Borrador", out).await?;
            show(&*services.snapshot(project).await?, out)?;
        }
        Command::Preview { project, brief } => preview(services, project, brief, out).await?,
        Command::Refine { project, request } => {
            let job = services.refine(project, request).await?;
            finish(services, job, "Cambio", out).await?;
            show(&*services.snapshot(project).await?, out)?;
        }
        Command::Script {
            project,
            text,
            limits,
        } => script(services, project, text, limits, out).await?,
        Command::Voice { project, file, at } => voice(services, project, file, at, out).await?,
        Command::Show { project } => show(&*services.snapshot(project).await?, out)?,
        change @ (Command::Split { .. }
        | Command::Remove { .. }
        | Command::Nest { .. }
        | Command::Unnest { .. }) => change_clips(services, change, out).await?,
        Command::Multicam {
            project,
            recordings,
        } => multicam(services, project, recordings, out).await?,
        Command::Undo { project } => show(&*services.undo(project).await?, out)?,
        Command::Redo { project } => show(&*services.redo(project).await?, out)?,
        Command::Export {
            project,
            output,
            formats,
            keep_loudness,
            platform,
            file,
            subtitles,
        } => {
            let options = ExportDto {
                subtitles: subtitles.into(),
                platform: platform.map(Into::into),
                ..export_options(output, &formats, !keep_loudness)
            };
            formats::deliver(services, project, options, file, out).await?;
        }
        Command::Formats { action } => formats::run(services, action, out).await?,
        Command::Profile {
            content,
            audience,
            goal,
            context,
            tone,
            notes,
        } => {
            let profile = EditorialProfileDto {
                content_types: content,
                audiences: audience,
                goals: goal,
                contexts: context,
                tones: tone,
                notes,
            };
            services.save_profile(profile).await?;
        }
        Command::WebSearch(search) => web::search(services, search, out).await?,
        Command::WebAdd {
            project,
            number,
            search,
        } => web::add(services, project, number, search, out).await?,
        Command::Credits { project } => web::credits(services, project, out).await?,
        Command::Rate { project, opinion } => publishing::rate(services, project, opinion).await?,
        Command::Title { action } => titles::run(services, action, out).await?,
        Command::Post { action } => publishing::run(services, action, out).await?,
        Command::Ai { action } => ai(services, action, out).await?,
        Command::Montage {
            project,
            inside,
            action,
        } => montage::run(services, project, inside, action, out).await?,
        Command::Examples { action } => examples::run(services, action, out).await?,
        Command::Options { action } => options::run(services, action, out).await?,
        Command::Rhythm { action } => rhythm::run(services, action, out).await?,
        Command::Brand { action } => brand::run(services, action, out).await?,
        Command::Effects { action } => effects::run(services, action, out).await?,
        Command::Sound { action } => sound::run(services, action, out).await?,
        Command::Color { action } => color::run(services, action, out).await?,
        Command::Consent { allow } => services.set_cloud_consent(allow).await?,
        Command::Space { action } => support::space(services, action, out).await?,
        Command::Diagnostics { file } => support::diagnostics(services, file, out).await?,
    }
    Ok(())
}

async fn create<S: Services>(
    services: &S,
    name: String,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let project = services.create(name).await?;
    writeln!(out, "{}", project.id)?;
    Ok(())
}

async fn preview<S: Services>(
    services: &S,
    project: Uuid,
    brief: Brief,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let request = AiRequestDto::Draft {
        brief: brief.into(),
    };
    let sent = services.preview_outbound(project, request).await?;
    writeln!(out, "{sent}")?;
    Ok(())
}

async fn keep_changes<S: Services>(
    services: &S,
    project: Uuid,
    clip: Uuid,
    inside: Option<Uuid>,
) -> Result<(), CliError> {
    let whole = services.snapshot(project).await?;
    let opened = inside.and_then(|sequence| whole.opened(sequence));
    let timeline = opened.as_ref().unwrap_or(&whole);
    let lost = timeline.lost_by_unnesting(clip);
    if lost.is_empty() {
        return Ok(());
    }
    let names = lost
        .into_iter()
        .map(|group| group.name(LanguageDto::Spanish));
    Err(CliError::LosesChanges(
        names.collect::<Vec<_>>().join(", ").to_lowercase(),
    ))
}

async fn change_clips<S: Services>(
    services: &S,
    command: Command,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let (project, inside, command) = match command {
        Command::Split {
            project,
            clip,
            at,
            inside,
        } => {
            let at_ticks = ticks(at);
            (
                project,
                inside,
                TimelineCommandDto::Split { clip, at_ticks },
            )
        }
        Command::Remove {
            project,
            clips,
            inside,
        } => {
            let ripple = true;
            let command = TimelineCommandDto::RemoveClips { clips, ripple };
            (project, inside, command)
        }
        Command::Nest {
            project,
            clips,
            inside,
        } => (project, inside, TimelineCommandDto::Nest { clips }),
        Command::Unnest {
            project,
            clip,
            inside,
            drop_changes,
        } => {
            if !drop_changes {
                keep_changes(services, project, clip, inside).await?;
            }
            (project, inside, TimelineCommandDto::Unnest { clip })
        }
        other => unreachable!("{other:?} does not change clips"),
    };
    edit(services, project, inside, vec![command], out).await
}

fn export_options(output: String, formats: &[String], social_loudness: bool) -> ExportDto {
    let chosen = FormatDto::ALL
        .into_iter()
        .filter(|format| formats.iter().any(|name| name == format.file_suffix()));
    ExportDto {
        output,
        formats: chosen.collect(),
        social_loudness,
        platform: None,
        settings: ExportSettingsDto::default(),
        subtitles: SubtitleOutputDto::InVideo,
    }
}

async fn export<S: Services>(
    services: &S,
    project: Uuid,
    options: ExportDto,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    if let Some(font) = &services.snapshot(project).await?.missing_font {
        writeln!(out, "Aviso: falta la letra «{font}» y se usa la del editor")?;
    }
    publishing::warn_about_length(services, project, options.platform, out).await?;
    let job = services.export(project, options).await?;
    let done = finish(services, job, "Exportación", out).await?;
    if let JobOutcome::Exported { paths } = done {
        for path in paths {
            writeln!(out, "{path}")?;
        }
    }
    web::remind(services, project, out).await
}

fn described(chosen: &AiModelDto) -> String {
    format!("{:?} {}", chosen.connection, chosen.model)
}

async fn ai<S: Services>(
    services: &S,
    action: AiAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let (task, chosen) = match action {
        AiAction::Show => {
            let settings = services.ai_settings().await?;
            for (name, chosen) in [
                ("Borradores", settings.drafts.as_ref()),
                ("Cambios", settings.changes.as_ref()),
            ] {
                let chosen = chosen.map_or_else(|| "sin IA".into(), described);
                writeln!(out, "{name}: {chosen}")?;
            }
            let posts = settings.posts.as_ref().map_or_else(
                || "la de los borradores, con un modelo más ligero si lo hay".into(),
                described,
            );
            writeln!(out, "Textos para publicar: {posts}")?;
            return Ok(());
        }
        AiAction::Log => return support::log(services, out).await,
        AiAction::Models { connection } => {
            for model in services.ai_models(connection.into()).await? {
                writeln!(out, "{model}")?;
            }
            return Ok(());
        }
        AiAction::Test { connection, model } => {
            let connection = connection.into();
            let elapsed = services.test_ai(AiModelDto { connection, model }).await?;
            writeln!(out, "Funciona: {elapsed} ms")?;
            return Ok(());
        }
        AiAction::Off { task } => (task, None),
        AiAction::Set {
            task,
            connection,
            model,
        } => {
            let connection = connection.into();
            (task, Some(AiModelDto { connection, model }))
        }
    };
    let mut settings = services.ai_settings().await?;
    match task {
        Task::Drafts => settings.drafts = chosen,
        Task::Changes => settings.changes = chosen,
        Task::Posts => settings.posts = chosen,
        Task::All => {
            settings.drafts.clone_from(&chosen);
            settings.changes = chosen;
            settings.posts = None;
        }
    }
    Ok(services.save_ai_settings(settings).await?)
}

async fn script<S: Services>(
    services: &S,
    project: Uuid,
    brief: String,
    limits: Limits,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let brief = Brief {
        brief,
        limits,
        example: Model::default(),
    };
    let job = services.write_script(project, brief.into()).await?;
    if let JobOutcome::ScriptWritten { voice } = finish(services, job, "Guion", out).await? {
        let prompt = voice.prompt(LanguageDto::Spanish);
        writeln!(
            out,
            "\n{}\n\nPrompt para tu IA de voz:\n\n{prompt}",
            voice.script
        )?;
    }
    Ok(())
}

async fn voice<S: Services>(
    services: &S,
    project: Uuid,
    file: String,
    at: i64,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let job = services.attach_voice(project, file, ticks(at)).await?;
    if let JobOutcome::VoiceAttached {
        without_captions: Some(reason),
        ..
    } = finish(services, job, "Voz", out).await?
    {
        writeln!(out, "Sin subtítulos: {}", messages::explain(&reason))?;
    }
    show(&*services.snapshot(project).await?, out)
}

async fn make<S: Services>(
    services: &S,
    name: String,
    files: Vec<String>,
    brief: BriefDto,
    output: String,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let project = services.create(name).await?.id;
    writeln!(out, "Proyecto {project}")?;
    import(services, project, files, out).await?;
    let job = services.generate_draft(project, brief).await?;
    finish(services, job, "Borrador", out).await?;
    show(&*services.snapshot(project).await?, out)?;
    let options = ExportDto {
        output,
        formats: Vec::new(),
        social_loudness: true,
        platform: None,
        settings: ExportSettingsDto::default(),
        subtitles: SubtitleOutputDto::InVideo,
    };
    export(services, project, options, out).await
}

async fn import<S: Services>(
    services: &S,
    project: Uuid,
    files: Vec<String>,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let job = services.import(project, files).await?;
    let outcome = finish(services, job, "Importación", out).await?;
    let JobOutcome::AssetsImported { assets } = outcome else {
        return Ok(());
    };
    for asset in assets {
        let job = services.analyze(project, asset).await?;
        finish(services, job, "Análisis", out).await?;
    }
    Ok(())
}

async fn multicam<S: Services>(
    services: &S,
    project: Uuid,
    recordings: Vec<Uuid>,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let job = services.create_multicam(project, recordings).await?;
    finish(services, job, "Sincronización", out).await?;
    show(&*services.snapshot(project).await?, out)
}

async fn edit<S: Services>(
    services: &S,
    project: Uuid,
    inside: Option<Uuid>,
    commands: Vec<TimelineCommandDto>,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let revision = services.snapshot(project).await?.revision;
    let commands = TimelineCommandDto::inside(inside, commands);
    show(&*services.apply(project, revision, commands).await?, out)
}

async fn finish<S: Services>(
    services: &S,
    job: JobId,
    name: &str,
    out: &mut (dyn Write + Send),
) -> Result<JobOutcome, CliError> {
    let started = Instant::now();
    let mut updates = services.watch(job).await?;
    let mut interrupted = false;
    loop {
        let update = tokio::select! {
            update = updates.next() => update,
            result = tokio::signal::ctrl_c(), if !interrupted => {
                result?;
                interrupted = true;
                services.cancel(job).await?;
                continue;
            }
        };
        let Some(status) = update else {
            return Err(ServiceError::Cancelled.into());
        };
        match status.state {
            JobState::Queued | JobState::Running { .. } => {}
            JobState::Succeeded { outcome } => {
                let seconds = started.elapsed().as_secs_f32();
                writeln!(out, "{name}: {seconds:.1} s")?;
                if let JobOutcome::TimelineEdited { summary, .. } = &outcome {
                    writeln!(out, "{summary}")?;
                }
                return Ok(outcome);
            }
            JobState::Failed { error } => return Err(error.into()),
            JobState::Cancelled => return Err(ServiceError::Cancelled.into()),
        }
    }
}

async fn transcript<S: Services>(
    services: &S,
    project: Uuid,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    for asset in services.assets(project).await? {
        writeln!(out, "{}  {}", asset.id, asset.path)?;
        if !asset.analyzed {
            continue;
        }
        let analysis = services.analysis(asset.id).await?;
        writeln!(
            out,
            "idioma {}, {} silencios, {} cambios de plano",
            analysis.language, analysis.silences, analysis.scene_cuts
        )?;
        for segment in analysis.segments {
            writeln!(
                out,
                "[{} - {}] {}",
                clock(segment.start_ticks),
                clock(segment.end_ticks),
                segment.text
            )?;
        }
    }
    Ok(())
}

const fn ticks(millis: i64) -> i64 {
    millis.saturating_mul(TICKS_PER_SECOND / 1000)
}

fn clock(ticks: i64) -> String {
    let millis = ticks / (TICKS_PER_SECOND / 1000);
    format!(
        "{:02}:{:02}.{:03}",
        millis / 60_000,
        millis / 1000 % 60,
        millis % 1000
    )
}

fn show(timeline: &TimelineDto, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    writeln!(
        out,
        "Revisión {}, {}x{}, {}",
        timeline.revision,
        timeline.width,
        timeline.height,
        clock(timeline.duration_ticks)
    )?;
    if let Some(font) = &timeline.missing_font {
        writeln!(out, "Aviso: falta la letra «{font}» y se usa la del editor")?;
    }
    show_tracks(timeline, &timeline.tracks, out)?;
    for nested in timeline
        .nested
        .iter()
        .filter(|nested| timeline.is_reachable(nested.id))
    {
        writeln!(
            out,
            "Anidado {} ({}), {}",
            timeline.nested_number(nested.id),
            nested.id,
            clock(nested.duration_ticks)
        )?;
        show_tracks(timeline, &nested.tracks, out)?;
    }
    Ok(())
}

fn show_tracks(
    timeline: &TimelineDto,
    tracks: &[TrackDto],
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    for track in tracks {
        writeln!(out, "{}", track.name)?;
        for clip in &track.clips {
            let content = match &clip.kind {
                ClipKind::Asset {
                    source_start_ticks, ..
                } => format!("origen {}", clock(*source_start_ticks)),
                ClipKind::Title { text } | ClipKind::Caption { text, .. } => text.clone(),
                ClipKind::Adjustment => "capa de ajuste".into(),
                ClipKind::Shape { .. } => "forma".into(),
                ClipKind::Nested { sequence, .. } => {
                    format!("anidado {}", timeline.nested_number(*sequence))
                }
            };
            writeln!(
                out,
                "  {}  {} - {}  {content}",
                clip.id,
                clock(clip.start_ticks),
                clock(clip.start_ticks + clip.duration_ticks)
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
