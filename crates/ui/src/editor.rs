mod assembly;
mod coloring;
pub(crate) mod stickers;

use crate::SharedServices;
use crate::assistants::{Assistants, Job};
use crate::brand;
use crate::captions::{self, Captions};
use crate::coloring as coloring_panel;
use crate::delivery::{self, Delivery, Sections};
use crate::examples::{self, Examples};
use crate::exchange::{self, Exchange};
use crate::file_names::suggested;
use crate::focus::{self, button, choices, control, slider};
use crate::inspector::{
    Fold, Group, Inspected, PresetMessage, Presets, Property, Section, heading,
};
use crate::keys::{Keys, Shortcut};
use crate::lanes::{self, Step};
use crate::menu::{Choice, Context, Menu};
use crate::meters::Meters;
use crate::monitor::Monitor;
use crate::montage::{self, Montage};
use crate::multicam;
use crate::nested::{self, Nested, Unnesting};
use crate::posts::{self, Posts};
use crate::project_canvas::{self, ProjectCanvas};
use crate::rhythm::{self, Rhythm};
use crate::scopes::Scopes;
use crate::source::{Mark, Source};
use crate::style;
use crate::texts::Language;
use crate::timeline::{
    Gesture, HEADER, Scene, Spot, Switch, Tool, clock, content_height, row_height, seconds,
};
use crate::toolbox::{self, Room, Toolbox};
use crate::voice::{self, Voice};
use crate::watch::Watch;
use crate::web;
use contracts::{
    AiRequestDto, AssetDto, BrandKitDto, BriefDto, ClipDto, ClipEdge, ClipKind, ColorDto,
    ColorSourceDto, CreditDto, Curve, ExportDto, FormatDto, JobId, JobKind, JobOutcome, JobState,
    JobStatusDto, LutDto, MontageDto, PausesDto, PlaceMode, PlatformDto, ProjectSummary, Result,
    ServiceError, SubtitleOutputDto, TICKS_PER_SECOND, ThumbnailDto, TimelineCommandDto,
    TimelineDto, TrackDto, TrackType, TrimStyle,
};
use iced::widget::canvas::{self, Cache};
use iced::widget::image::Handle;
use iced::widget::pane_grid::{self, ResizeEvent};
use iced::widget::{
    Column, Row, Space, column, container, mouse_area, progress_bar, responsive, row, scrollable,
    shader, stack, text, text_input,
};
use iced::{Center, Element, Fill, Point, Rectangle, Size, Subscription, Task};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;
use video_surface::VideoSurface;

const TITLE_SECONDS: i64 = 3;
const STILL_SECONDS: i64 = 5;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Leave,
    ChooseAssistants,
    Loaded(Result<Arc<TimelineDto>>),
    AssetsLoaded(Result<Vec<AssetDto>>),
    Applied(Result<Arc<TimelineDto>>),
    Thumbnail(Uuid, i64, Result<ThumbnailDto>),
    Waveform(Uuid, Result<Vec<u8>>),
    Gesture(Gesture),
    Shortcut(Shortcut),
    Edit(TimelineCommandDto),
    Adjusting(Property, f32),
    Adjusted(Property),
    ColorMoved(ColorDto),
    ColorChosen(ColorDto),
    ColorAccepted,
    LutOpened,
    LutChosen(Option<PathBuf>),
    ScopesToggled,
    CurveChosen(Curve, Group),
    CurveMoved([i16; 4], Group),
    CurveAccepted(Group),
    Unfolded(Section),
    Folded(Fold),
    Presets(PresetMessage),
    Coloring(coloring_panel::Message),
    FollowFace(Uuid),
    MaskFace(Uuid),
    Stabilise(Uuid, f32),
    SaveBrand,
    BrandSaved(Result<()>),
    JumpedTo(i64),
    TextTyped(String),
    TextAccepted,
    TextEdited(iced::widget::text_editor::Action),
    Captions(captions::Message),
    SubtitlesChosen(SubtitleOutputDto),
    ChooseFiles,
    FilesChosen(Vec<PathBuf>),
    Place(Uuid, PlaceMode),
    SourceOpened(Uuid),
    ViewChosen(bool),
    SourceScrubbed(f64),
    Marked(Mark),
    PlaceSource(PlaceMode),
    RecordingChosen(Uuid),
    RecordingsCleared,
    CreateMulticam,
    CameraChosen(usize),
    PanelResized(ResizeEvent),
    AddTitle,
    AddTrack(TrackType),
    ToolChosen(Tool),
    SnappingToggled,
    ZoomChosen(f32),
    Transport(Transport),
    BriefTyped(String),
    MinimumChosen(u32),
    MaximumChosen(u32),
    Generate,
    ConsentAnswered(bool),
    ConsentSaved(Result<()>),
    OutboundReady(Result<String>),
    RequestTyped(String),
    Dictate(Prompt),
    DictationStarted(Result<()>),
    Dictated(Prompt, Result<String>),
    Refine,
    ShowExport(bool),
    FormatToggled(FormatDto),
    LoudnessToggled,
    ChooseExport,
    ExportStarted(String, Result<JobId>),
    Delivery(delivery::Message),
    Canvas(project_canvas::Message),
    UnnestAnswered(nested::Answer),
    Sticker(stickers::Event),
    Exchange(exchange::Message),
    ExportChosen(Option<PathBuf>),
    ReplaceAnswered(Option<bool>),
    JobStarted(Result<JobId>),
    PreviewStarted(Result<Option<JobId>>),
    JobChanged(JobStatusDto),
    CancelJob(JobId),
    Ignored,
    NoticeClosed,
    MenuClosed,
    Chosen(Choice),
    Copied(Afterwards, Result<String>),
    TimelineScrolled(f32),
    NestedClosed,
    Web(web::Event),
    Voice(voice::Message),
    Posts(posts::Message),
    PlatformToggled(PlatformDto),
    MenuAsked(Rectangle),
    Examples(examples::Message),
    Tools(toolbox::Message),
    Rhythm(rhythm::Message),
    BrandLoaded(Result<BrandKitDto>),
    Branded(bool),
    Montage(montage::Message),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prompt {
    Brief,
    Request,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dictating {
    Listening(Prompt),
    Writing(Prompt),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Afterwards {
    Nothing,
    Remove,
    Duplicate { at: i64 },
}

struct Exporting {
    is_own_shape: bool,
    delivery: Delivery,
    formats: Vec<FormatDto>,
    social_loudness: bool,
    platform: Option<PlatformDto>,
    subtitles: SubtitleOutputDto,
    unconfirmed: Option<ExportDto>,
}

fn replace_question(export: &ExportDto, language: Language) -> Element<'_, Message> {
    let path = export.replaceable_subtitles().unwrap_or_default();
    let name = file_name(&path.to_string_lossy());
    let question = match language {
        Language::Spanish => {
            format!("«{name}» ya existe junto al vídeo. ¿Quieres reemplazarlo?")
        }
        Language::English => {
            format!("“{name}” already exists next to the video. Do you want to replace it?")
        }
    };
    row![
        text(question).size(12).width(Fill),
        action(
            language.pick("Reemplazar", "Replace"),
            Some(Message::ReplaceAnswered(Some(true))),
        ),
        action(
            language.pick("Guardar con un número", "Save with a number"),
            Some(Message::ReplaceAnswered(Some(false))),
        ),
        action(
            language.pick("Cancelar", "Cancel"),
            Some(Message::ReplaceAnswered(None)),
        ),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

impl Exporting {
    fn toggle_format(&mut self, format: FormatDto) {
        match self.formats.iter().position(|chosen| *chosen == format) {
            Some(index) => drop(self.formats.remove(index)),
            None => self.formats.push(format),
        }
    }

    fn toggle(&mut self, platform: PlatformDto) {
        if self.platform == Some(platform) {
            self.platform = None;
            return;
        }
        self.platform = Some(platform);
        self.delivery.without_hdr();
        self.formats = vec![platform.preset().format];
        self.social_loudness = true;
    }

    fn view(
        &self,
        duration: i64,
        (offers, asks_subtitles): (bool, bool),
        sections: Sections,
        language: Language,
    ) -> Element<'_, Message> {
        let platforms = (offers || self.platform.is_some()).then(|| {
            let platforms = posts::platforms(|platform| self.platform == Some(platform));
            row![
                Space::new().width(Fill),
                text(language.pick("Ajustar a", "Set up for")).size(12),
                Element::from(platforms).map(Message::PlatformToggled),
            ]
            .spacing(8)
            .align_y(Center)
        });
        let notice = self
            .platform
            .and_then(|platform| platform.length_notice(duration, language.into()));
        let notice = notice.map(|notice| {
            let anyway =
                language.pick("Puedes exportarlo igualmente.", "You can export it anyway.");
            row![
                Space::new().width(Fill),
                text(format!("{notice} {anyway}"))
                    .size(12)
                    .style(text::warning),
            ]
        });
        let delivery = (self.delivery).view(sections, duration, self.platform.is_some(), language);
        let delivery = delivery.map(Message::Delivery);
        let sends = sections.edit || self.delivery.is_expanded;
        let more = (!sections.is_whole()).then(|| {
            let label = if self.delivery.is_expanded {
                language.pick("Menos ajustes", "Fewer settings")
            } else {
                language.pick("Más ajustes", "More settings")
            };
            action(label, Some(Message::Delivery(delivery::Message::MoreShown)))
        });
        let send = sends.then(|| {
            let label = language.pick("Llevar a otro editor…", "Send to another editor…");
            action(label, Some(Message::Exchange(exchange::Message::Opened)))
        });
        let others = row![Space::new().width(Fill), more, send].spacing(8);
        let subtitles = (asks_subtitles || self.subtitles != SubtitleOutputDto::InVideo)
            .then(|| captions::outputs(self.subtitles, language, Message::SubtitlesChosen));
        column![
            platforms,
            delivery,
            self.options(language),
            subtitles,
            others,
            notice
        ]
        .spacing(8)
        .into()
    }

    fn options(&self, language: Language) -> Element<'_, Message> {
        let toggle = |label, active, message| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(active))
                .on_press(message)
        };
        let formats = FormatDto::ALL.into_iter().fold(
            row![
                Space::new().width(Fill),
                text(language.pick("Formatos", "Formats")).size(12)
            ],
            |row, format| {
                let chosen = self.formats.contains(&format);
                row.push(toggle(
                    format.name(),
                    chosen,
                    Message::FormatToggled(format),
                ))
            },
        );
        let is_shaped = self.is_own_shape || !self.formats.is_empty();
        let ready = is_shaped && self.delivery.has_valid_quality();
        formats
            .push(toggle(
                language.pick(
                    "Volumen para redes (−14 LUFS)",
                    "Social loudness (−14 LUFS)",
                ),
                self.social_loudness,
                Message::LoudnessToggled,
            ))
            .push(toggle(
                language.pick("Preparar otro después", "Prepare another after"),
                self.delivery.stays_open,
                Message::Delivery(delivery::Message::OpenKept),
            ))
            .push(
                button(text(language.pick("Guardar como…", "Save as…")).size(12))
                    .style(style::chosen)
                    .on_press_maybe(ready.then_some(Message::ChooseExport)),
            )
            .push(action("✕", Some(Message::ShowExport(false))))
            .spacing(8)
            .align_y(Center)
            .into()
    }
}

#[derive(Clone, Debug)]
enum Change {
    Apply(Vec<TimelineCommandDto>),
    FollowFace(Uuid),
    MaskFace(Uuid),
    BalanceColor(Uuid, i64),
    MatchColor(Vec<Uuid>, ColorSourceDto),
    FollowWithStep(Uuid, Uuid),
    CutOnBeat(Vec<Uuid>),
    RemovePauses(u64, Vec<Uuid>, PausesDto),
    Branded(bool),
    SplitScenes(Uuid),
    OpenVersion(Uuid),
    Undo,
    Redo,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Transport {
    Start,
    PreviousFrame,
    PlayPause,
    NextFrame,
    End,
}

pub(crate) struct Editor {
    services: SharedServices,
    surface: Arc<dyn VideoSurface>,
    watch: Watch,
    project: ProjectSummary,
    timeline: Option<Arc<TimelineDto>>,
    nested: Nested,
    assets: Vec<AssetDto>,
    names: HashMap<Uuid, String>,
    waveforms: HashMap<Uuid, Vec<u8>>,
    thumbnails: HashMap<(Uuid, i64), Handle>,
    requested: HashSet<(Uuid, i64)>,
    selection: HashSet<Uuid>,
    clipboard: Option<String>,
    menu: Option<Menu>,
    source: Option<Source>,
    recordings: Vec<Uuid>,
    viewer: Viewer,
    next_playhead: Option<i64>,
    panels: pane_grid::State<Panel>,
    lanes_offset: f32,
    changes: VecDeque<Change>,
    applying: bool,
    inspected: Option<Inspected>,
    scopes: Option<Scopes>,
    prepared: HashSet<Uuid>,
    playhead: i64,
    playing: bool,
    zoom: f32,
    scroll: f32,
    tool: Tool,
    snapping: bool,
    cache: Cache,
    size: Size,
    brief: String,
    limits: (u32, u32),
    request: String,
    dictating: Option<Dictating>,
    replies: Vec<String>,
    outbound: Option<String>,
    asked: Option<AiRequestDto>,
    jobs: Vec<JobStatusDto>,
    notice: Option<String>,
    exporting: Option<Exporting>,
    web: web::Search,
    duty: Option<&'static str>,
    voice: Voice,
    posts: Posts,
    examples: Examples,
    toolbox: Toolbox,
    rhythm: Rhythm,
    outputs: HashMap<JobId, String>,
    canvas: Option<ProjectCanvas>,
    unnesting: Option<Unnesting>,
    stickers: HashMap<JobId, i64>,
    exchange: Exchange,
    kit: Arc<BrandKitDto>,
    presets: Presets,
    meters: Meters,
    montage: Montage,
    coloring: coloring_panel::Coloring,
    captions: Captions,
}

#[derive(Clone, Copy, Debug)]
enum Viewer {
    Program,
    Source,
}

#[derive(Clone, Copy, Debug)]
enum Panel {
    Media,
    Monitor,
    Side,
    Timeline,
}

const PANEL_RATIOS: [f32; 3] = [0.65, 0.2, 0.75];

fn ratios(node: &pane_grid::Node, found: &mut Vec<f32>) {
    if let pane_grid::Node::Split { ratio, a, b, .. } = node {
        found.push(*ratio);
        ratios(a, found);
        ratios(b, found);
    }
}

fn panels(saved: &[f32]) -> pane_grid::State<Panel> {
    use pane_grid::{Axis, Configuration};
    let ratio = |index: usize| {
        saved
            .get(index)
            .copied()
            .filter(|ratio| (0.05..=0.95).contains(ratio))
            .unwrap_or(PANEL_RATIOS[index])
    };
    let split = |axis, ratio, a, b| Configuration::Split {
        axis,
        ratio,
        a: Box::new(a),
        b: Box::new(b),
    };
    let right = split(
        Axis::Vertical,
        ratio(2),
        Configuration::Pane(Panel::Monitor),
        Configuration::Pane(Panel::Side),
    );
    let top = split(
        Axis::Vertical,
        ratio(1),
        Configuration::Pane(Panel::Media),
        right,
    );
    pane_grid::State::with_configuration(split(
        Axis::Horizontal,
        ratio(0),
        top,
        Configuration::Pane(Panel::Timeline),
    ))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "media lengths stay far below the limit"
)]
fn to_ticks(seconds: f64) -> i64 {
    (seconds * TICKS_PER_SECOND as f64) as i64
}

impl Editor {
    pub(crate) fn open(
        services: SharedServices,
        surface: Arc<dyn VideoSurface>,
        project: ProjectSummary,
        size: Size,
        language: Language,
        layout: &[f32],
    ) -> (Self, Task<Message>) {
        let notice = services
            .open(project.id)
            .err()
            .map(|error| language.error(&error));
        let editor = Self {
            watch: Watch::new(Arc::clone(&services), Arc::clone(&surface)),
            services,
            surface,
            project,
            timeline: None,
            nested: Nested::default(),
            assets: Vec::new(),
            names: HashMap::new(),
            waveforms: HashMap::new(),
            thumbnails: HashMap::new(),
            requested: HashSet::new(),
            selection: HashSet::new(),
            clipboard: None,
            menu: None,
            source: None,
            recordings: Vec::new(),
            viewer: Viewer::Program,
            next_playhead: None,
            panels: panels(layout),
            lanes_offset: 0.0,
            changes: VecDeque::new(),
            applying: false,
            inspected: None,
            scopes: None,
            prepared: HashSet::new(),
            playhead: 0,
            playing: false,
            zoom: 60.0,
            scroll: 0.0,
            tool: Tool::Select,
            snapping: true,
            cache: Cache::new(),
            size,
            brief: String::new(),
            limits: (20, 40),
            request: String::new(),
            dictating: None,
            replies: Vec::new(),
            outbound: None,
            asked: None,
            jobs: Vec::new(),
            notice,
            exporting: None,
            web: web::Search::default(),
            duty: None,
            voice: Voice::default(),
            posts: Posts::new(language),
            examples: Examples::default(),
            toolbox: Toolbox::default(),
            rhythm: Rhythm::default(),
            outputs: HashMap::new(),
            canvas: None,
            unnesting: None,
            stickers: HashMap::new(),
            exchange: Exchange::default(),
            kit: Arc::default(),
            presets: Presets::default(),
            meters: Meters::default(),
            montage: Montage::default(),
            coloring: coloring_panel::Coloring::default(),
            captions: Captions::default(),
        };
        let services = Arc::clone(&editor.services);
        let id = editor.project.id;
        let load = Task::perform(async move { services.snapshot(id).await }, Message::Loaded);
        let voice = Voice::load(&editor.services, id).map(Message::Voice);
        let examples = Examples::load(&editor.services).map(Message::Examples);
        let posts = Posts::load(&editor.services, id).map(Message::Posts);
        let tools = editor.load_tools();
        let task = Task::batch([
            load,
            editor.load_assets(),
            voice,
            posts,
            examples,
            editor.load_kit(),
            editor.load_presets(),
            editor.load_colors(),
            tools,
        ]);
        (editor, task)
    }

    fn load_kit(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::perform(async move { services.brand().await }, Message::BrandLoaded)
    }

    pub(crate) fn layout(&self) -> Vec<f32> {
        let mut found = Vec::new();
        ratios(self.panels.layout(), &mut found);
        found
    }

    pub(crate) fn resized(&mut self, size: Size) {
        self.size = size;
    }

    pub(crate) fn frames(&self) -> Subscription<()> {
        self.watch.frames(self.playing)
    }

    pub(crate) fn frame(&mut self) {
        if let Some(scopes) = &mut self.scopes
            && let Some(sample) = self.surface.latest_sample()
        {
            scopes.update(&sample);
        }
        let state = self.services.state();
        self.playing = state.playing;
        if self.toolbox.shows("track.meters") {
            self.meters.update(self.services.levels(), self.playing);
        }
        if self.watching_source() {
            if let Some(source) = &mut self.source {
                source.position = state.position_ticks;
            }
            return;
        }
        if self.playhead == state.position_ticks {
            return;
        }
        self.playhead = state.position_ticks;
        let visible = self.visible_seconds();
        let at = seconds(self.playhead);
        if self.playing && (at < self.scroll || at > self.scroll + visible) {
            self.scroll = (at - visible * 0.1).max(0.0);
            self.cache.clear();
        }
    }

    fn visible_seconds(&self) -> f32 {
        ((self.size.width - HEADER - 16.0) / self.zoom).max(0.1)
    }

    fn load_assets(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(
            async move { services.assets(id).await },
            Message::AssetsLoaded,
        )
    }

    fn apply(&mut self, commands: Vec<TimelineCommandDto>) -> Task<Message> {
        let commands = TimelineCommandDto::inside(self.nested.sequence(), commands);
        self.change(Change::Apply(commands))
    }

    fn change(&mut self, change: Change) -> Task<Message> {
        self.unnesting = None;
        self.changes.push_back(change);
        self.next_change()
    }

    fn next_change(&mut self) -> Task<Message> {
        let Some(revision) = self.timeline.as_ref().map(|timeline| timeline.revision) else {
            self.changes.clear();
            return Task::none();
        };
        if self.applying {
            return Task::none();
        }
        let Some(change) = self.changes.pop_front() else {
            return Task::none();
        };
        self.applying = true;
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(
            async move {
                match change {
                    Change::Apply(commands) => services.apply(id, revision, commands).await,
                    Change::FollowFace(clip) => services.follow_face(id, clip).await,
                    Change::MaskFace(clip) => services.mask_face(id, clip).await,
                    Change::BalanceColor(clip, at) => services.balance_color(id, clip, at).await,
                    Change::MatchColor(clips, source) => {
                        services.match_color(id, clips, source).await
                    }
                    Change::FollowWithStep(clip, step) => {
                        services.follow_with_step(id, clip, step).await
                    }
                    Change::CutOnBeat(clips) => services.cut_on_beat(id, clips).await,
                    Change::RemovePauses(revision, clips, pauses) => {
                        services.remove_pauses(id, revision, clips, pauses).await
                    }
                    Change::Branded(branded) => services.set_branded(id, branded).await,
                    Change::SplitScenes(clip) => services.split_scenes(id, clip).await,
                    Change::OpenVersion(version) => services.open_version(id, version).await,
                    Change::Undo => services.undo(id).await,
                    Change::Redo => services.redo(id).await,
                }
            },
            Message::Applied,
        )
    }

    fn reload(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(async move { services.snapshot(id).await }, Message::Loaded)
    }

    fn applied(&mut self, result: Result<Arc<TimelineDto>>, language: Language) -> Task<Message> {
        self.applying = false;
        match result {
            Ok(timeline) => {
                self.notice = None;
                let shown = self.show(timeline);
                if let Some(at) = self.next_playhead.take() {
                    self.seek_program(at);
                }
                Task::batch([shown, self.next_change()])
            }
            Err(error) => {
                self.next_playhead = None;
                self.changes.clear();
                self.inspect();
                self.fail(&error, language);
                if matches!(error, ServiceError::Conflict { .. }) {
                    self.reload()
                } else {
                    Task::none()
                }
            }
        }
    }

    fn copy(&self, afterwards: Afterwards) -> Task<Message> {
        if self.selection.is_empty() {
            return Task::none();
        }
        let services = Arc::clone(&self.services);
        let (id, clips) = (self.project.id, self.selected());
        Task::perform(
            async move { services.copy(id, clips).await },
            move |result| Message::Copied(afterwards, result),
        )
    }

    fn copied(&mut self, afterwards: Afterwards, content: String) -> Task<Message> {
        match afterwards {
            Afterwards::Nothing => self.clipboard = Some(content),
            Afterwards::Remove => {
                self.clipboard = Some(content);
                let clips = self.selected();
                return self.apply(vec![TimelineCommandDto::RemoveClips {
                    clips,
                    ripple: false,
                }]);
            }
            Afterwards::Duplicate { at } => {
                return self.apply(vec![TimelineCommandDto::PasteClips {
                    content,
                    at_ticks: at,
                    mode: PlaceMode::Insert,
                }]);
            }
        }
        Task::none()
    }

    fn duplicate(&self) -> Task<Message> {
        let end = self
            .clips()
            .filter(|(_, clip)| self.selection.contains(&clip.id))
            .map(|(_, clip)| clip.start_ticks + clip.duration_ticks)
            .max();
        end.map_or_else(Task::none, |at| self.copy(Afterwards::Duplicate { at }))
    }

    fn load_tools(&self) -> Task<Message> {
        Toolbox::load(&self.services, self.project.id).map(Message::Tools)
    }

    fn tools_changed(&mut self, message: toolbox::Message, language: Language) -> Task<Message> {
        match &message {
            toolbox::Message::Loaded(Err(error)) | toolbox::Message::Saved(Err(error)) => {
                self.fail(error, language);
            }
            toolbox::Message::Loaded(Ok((view, _))) if self.toolbox.picked_for_the_user(view) => {
                self.replies.push(view.explained(language.into()));
            }
            _ => {}
        }
        let project = self.project.id;
        let task = self.toolbox.update(message, &self.services, project);
        if let Some(inspected) = &mut self.inspected {
            inspected.show_only(self.toolbox.visible_on(inspected.clip));
        }
        task.map(Message::Tools)
    }

    fn spot(&self) -> Spot {
        let at = self.playhead;
        let clip = self.inspected.as_ref().map(|inspected| inspected.clip);
        clip.map_or(Spot::Ruler { marker: None, at }, |clip| Spot::Clip {
            clip,
            at,
        })
    }

    fn chosen(&mut self, choice: Choice, language: Language) -> Task<Message> {
        self.menu = None;
        self.toolbox.close();
        match choice {
            Choice::Edit(commands) => self.edit_from_menu(commands),
            Choice::Copy => self.copy(Afterwards::Nothing),
            Choice::Cut => self.copy(Afterwards::Remove),
            Choice::Duplicate => self.duplicate(),
            Choice::Paste { at, mode } => self.paste(at, mode),
            Choice::Title(at) => self.add_title(at, language),
            Choice::Toggle(track, switch) => self.toggle(track, switch),
            Choice::Open(clip) => self.open_nested(clip),
            Choice::Brand(branded) => self.change(Change::Branded(branded)),
            Choice::Do(shortcut) => self.shortcut(shortcut),
            Choice::More(spot) => self.tools_changed(toolbox::Message::Opened(spot), language),
            Choice::TrackEffects(track) => self.open_track_effects(track, language),
            Choice::Captions => self.captions_changed(captions::Message::Shown(true), language),
            Choice::Sticker(at) => self.sticker_changed(stickers::Event::Asked(at), language),
            Choice::ImportSubtitles => self.captions_changed(captions::Message::Import, language),
            Choice::Export => self.export(Message::ShowExport(true)),
            Choice::ExportMore => {
                let opened = self.export(Message::ShowExport(true));
                if let Some(exporting) = &mut self.exporting {
                    exporting.delivery.is_expanded = true;
                }
                opened
            }
            Choice::Canvas => {
                self.exporting = None;
                self.exchange = Exchange::default();
                self.canvas = self.timeline.as_deref().map(ProjectCanvas::of);
                Task::none()
            }
            Choice::Exchange => self.exchanged(exchange::Message::Opened, language),
            Choice::CutOnBeat => self.change(Change::CutOnBeat(self.selected())),
            Choice::FindPauses => {
                self.exporting = None;
                let clips = self.selected();
                self.propose_pauses(clips, PausesDto::default())
            }
            Choice::Montage(message) => self.montage_changed(message, language),
            Choice::SelectFrom(at) => {
                self.selection = self
                    .clips()
                    .filter(|(track, clip)| {
                        !track.locked && clip.start_ticks + clip.duration_ticks > at
                    })
                    .map(|(_, clip)| clip.id)
                    .collect();
                self.inspect();
                self.cache.clear();
                Task::none()
            }
        }
    }

    fn edit_from_menu(&mut self, commands: Vec<TimelineCommandDto>) -> Task<Message> {
        let timeline = self.timeline.as_deref();
        self.unnesting = timeline.and_then(|timeline| Unnesting::of(timeline, &commands));
        if self.unnesting.is_some() {
            return Task::none();
        }
        self.apply(commands)
    }

    fn unnest_answered(&mut self, answer: &nested::Answer) -> Task<Message> {
        match (self.unnesting.take(), answer) {
            (Some(asked), nested::Answer::Unnest) => self.apply(vec![asked.command()]),
            _ => Task::none(),
        }
    }

    fn open_track_effects(&mut self, track: Uuid, language: Language) -> Task<Message> {
        let clips = self.clips().filter(|(own, _)| own.id == track);
        let nearest = clips.min_by_key(|(_, clip)| (clip.start_ticks - self.playhead).abs());
        let Some(clip) = nearest.map(|(_, clip)| clip.id) else {
            return Task::none();
        };
        self.selection = HashSet::from([clip]);
        self.inspect();
        self.cache.clear();
        let shown = toolbox::Message::Revealed("track.sound-effects");
        let task = self.tools_changed(shown, language);
        if let Some(inspected) = &mut self.inspected {
            inspected.open_track(track);
        }
        task
    }

    fn open_nested(&mut self, clip: Uuid) -> Task<Message> {
        let found = self.clips().find(|(_, found)| found.id == clip);
        let Some(clip) = found.map(|(_, clip)| clip.clone()) else {
            return Task::none();
        };
        let playhead = self.nested.enter(&clip, self.playhead);
        playhead.map_or_else(Task::none, |playhead| self.change_level(playhead))
    }

    fn close_nested(&mut self) -> Task<Message> {
        let playhead = self.nested.leave();
        playhead.map_or_else(Task::none, |playhead| self.change_level(playhead))
    }

    fn change_level(&mut self, playhead: i64) -> Task<Message> {
        self.unnesting = None;
        self.selection.clear();
        self.timeline = self.nested.shown();
        self.look_at(playhead);
        self.inspect();
        self.rhythm.close();
        Task::batch([self.load_pictures(), self.measure_beats()])
    }

    fn look_at(&mut self, playhead: i64) {
        self.next_playhead = None;
        self.scroll = 0.0;
        self.cache.clear();
        self.services.pause();
        if let Err(error) = self.open_program() {
            tracing::warn!(%error, "the nested clip could not be shown");
        }
        self.viewer = Viewer::Program;
        self.seek_program(playhead);
    }

    fn open_program(&self) -> Result<()> {
        let project = self.project.id;
        self.nested.sequence().map_or_else(
            || self.services.open(project),
            |sequence| self.services.open_nested(project, sequence),
        )
    }

    fn paste(&mut self, at_ticks: i64, mode: PlaceMode) -> Task<Message> {
        let Some(content) = self.clipboard.clone() else {
            return Task::none();
        };
        self.apply(vec![TimelineCommandDto::PasteClips {
            content,
            at_ticks,
            mode,
        }])
    }

    fn add_title(&mut self, at_ticks: i64, language: Language) -> Task<Message> {
        self.apply(vec![TimelineCommandDto::PlaceTitle {
            text: language.pick("Título", "Title").into(),
            at_ticks,
            duration_ticks: TITLE_SECONDS * TICKS_PER_SECOND,
        }])
    }

    fn open_menu(&mut self, spot: Spot, at: Point) {
        if let Spot::Clip { clip, .. } = spot
            && !self.selection.contains(&clip)
        {
            self.selection = self.with_groups(&HashSet::from([clip]));
            self.inspect();
            self.cache.clear();
        }
        let at = Point::new(at.x, at.y - self.lanes_offset);
        self.menu = Some(Menu { spot, at });
    }

    fn ask_menu(&mut self, area: Rectangle) {
        let Some(timeline) = &self.timeline else {
            return;
        };
        let view = lanes::View {
            area,
            zoom: self.zoom,
            scroll: self.scroll,
            offset: self.lanes_offset,
        };
        let (spot, at) = lanes::menu(timeline, &self.selection, self.playhead, &view);
        self.open_menu(spot, at);
    }

    fn step_to_clip(&mut self, step: Step) -> Task<Message> {
        let Some(timeline) = self.timeline.clone() else {
            return Task::none();
        };
        let found = lanes::step(&timeline, &self.selection, self.playhead, step)
            .and_then(|id| lanes::place(&timeline, id));
        let Some((top, track, clip)) = found else {
            return Task::none();
        };
        self.selection = self.with_groups(&HashSet::from([clip.id]));
        let visible = self.visible_seconds();
        let start = seconds(clip.start_ticks);
        if start < self.scroll || start > self.scroll + visible * 0.9 {
            self.scroll = (start - visible * 0.1).max(0.0);
        }
        self.inspect();
        self.cache.clear();
        focus::reveal(lanes::SCROLL, top, row_height(track.kind))
    }

    #[cfg(test)]
    pub(crate) fn needs_frame(&self) -> bool {
        self.playing || self.watch.has_changed()
    }

    #[cfg(test)]
    pub(crate) const fn project_id(&self) -> Uuid {
        self.project.id
    }

    #[cfg(test)]
    pub(crate) fn typed_request(&self) -> &str {
        &self.request
    }

    #[cfg(test)]
    pub(crate) fn clip_count(&self) -> usize {
        self.clips().count()
    }

    fn clips(&self) -> impl Iterator<Item = (&TrackDto, &ClipDto)> {
        self.timeline
            .iter()
            .flat_map(|timeline| &timeline.tracks)
            .flat_map(|track| track.clips.iter().map(move |clip| (track, clip)))
    }

    fn show(&mut self, timeline: Arc<TimelineDto>) -> Task<Message> {
        let (timeline, returned) = self.nested.update(timeline);
        let end = timeline.duration_ticks;
        self.timeline = Some(timeline);
        if let Some(playhead) = returned {
            self.look_at(playhead);
        }
        if self.next_playhead.is_none() && self.playhead > end {
            self.seek_program(end);
        }
        let known: HashSet<_> = self.clips().map(|(_, clip)| clip.id).collect();
        self.selection.retain(|id| known.contains(id));
        self.inspect();
        self.cache.clear();
        self.rhythm.close();
        Task::batch([self.load_pictures(), self.measure_beats()])
    }

    fn measure_beats(&mut self) -> Task<Message> {
        let Some(timeline) = &self.timeline else {
            return Task::none();
        };
        let project = self.project.id;
        let measured = self.rhythm.measure(&self.services, project, timeline);
        measured.map(Message::Rhythm)
    }

    fn propose_pauses(&mut self, clips: Vec<Uuid>, pauses: PausesDto) -> Task<Message> {
        let project = self.project.id;
        let proposed = self.rhythm.propose(&self.services, project, clips, pauses);
        proposed.map(Message::Rhythm)
    }

    fn canvas_changed(&mut self, message: project_canvas::Message) -> Task<Message> {
        let is_closing = matches!(message, project_canvas::Message::Closed);
        let is_applied = matches!(message, project_canvas::Message::Applied);
        let Some(canvas) = &mut self.canvas else {
            return Task::none();
        };
        canvas.update(message);
        let command = is_applied.then(|| canvas.command()).flatten();
        if is_closing || command.is_some() {
            self.canvas = None;
        }
        command.map_or_else(Task::none, |command| self.apply(vec![command]))
    }

    fn exchanged(&mut self, message: exchange::Message, language: Language) -> Task<Message> {
        if matches!(message, exchange::Message::Opened) {
            self.exporting = None;
            self.canvas = None;
        }
        let project = (self.project.id, self.project.name.as_str());
        let (task, after) = self.exchange.update(&self.services, project, message);
        let task = task.map(Message::Exchange);
        match after {
            exchange::After::Nothing => task,
            exchange::After::Reload => Task::batch([task, self.load_assets(), self.reload()]),
            exchange::After::Failed(error) => {
                self.fail(&error, language);
                task
            }
        }
    }

    fn rhythm_changed(&mut self, message: rhythm::Message, language: Language) -> Task<Message> {
        match message {
            rhythm::Message::Measured(asset, Ok(found)) => {
                self.rhythm.measured(asset, found);
                self.cache.clear();
            }
            rhythm::Message::Measured(_, Err(error)) => {
                tracing::warn!(%error, "the beats of a song were not found");
            }
            rhythm::Message::Found(pauses, Ok(found)) => self.rhythm.found(pauses, found),
            rhythm::Message::Found(_, Err(error)) => {
                self.rhythm.close();
                self.fail(&error, language);
            }
            rhythm::Message::Toggled(pauses) => {
                let clips = self.rhythm.proposed_clips();
                return self.propose_pauses(clips, pauses);
            }
            rhythm::Message::Remove => {
                if let Some(removal) = self.rhythm.accept() {
                    let rhythm::Removal {
                        revision,
                        clips,
                        pauses,
                    } = removal;
                    return self.change(Change::RemovePauses(revision, clips, pauses));
                }
            }
            rhythm::Message::Closed => {
                self.rhythm.close();
            }
        }
        Task::none()
    }

    fn inspect(&mut self) {
        let Some(timeline) = self.timeline.clone() else {
            self.inspected = None;
            return;
        };
        let chosen: Vec<_> = self
            .clips()
            .filter(|(_, clip)| self.selection.contains(&clip.id))
            .map(|(track, clip)| {
                Inspected::new(track.kind, clip, &timeline).with_kit(Arc::clone(&self.kit))
            })
            .collect();
        let before = self.inspected.take();
        self.inspected = match <[Inspected; 1]>::try_from(chosen) {
            Ok([mut only]) => {
                only.set_presets(self.presets.clone());
                only.keep_folds(before.as_ref());
                let visible = self.toolbox.visible_on(only.clip);
                Some(only.showing(visible))
            }
            Err(_) => None,
        };
        self.settle_colors();
    }

    fn load_pictures(&mut self) -> Task<Message> {
        let wanted: std::collections::BTreeSet<(Uuid, i64)> = self
            .clips()
            .filter(|(track, clip)| track.kind == TrackType::Video && !clip.disabled)
            .filter_map(|(_, clip)| match clip.kind {
                ClipKind::Asset {
                    asset_id,
                    source_start_ticks,
                } => Some((asset_id, source_start_ticks)),
                _ => None,
            })
            .chain(self.assets.iter().map(|asset| (asset.id, 0)))
            .collect();
        let visual: HashSet<_> = self
            .assets
            .iter()
            .filter(|asset| asset.has_video)
            .map(|asset| asset.id)
            .collect();
        let mut tasks = Vec::new();
        for key in wanted {
            if !visual.contains(&key.0) || !self.requested.insert(key) {
                continue;
            }
            let services = Arc::clone(&self.services);
            let project = self.project.id;
            tasks.push(Task::perform(
                async move { services.thumbnail(project, key.0, key.1).await },
                move |result| Message::Thumbnail(key.0, key.1, result),
            ));
        }
        Task::batch(tasks)
    }

    fn load_waveforms(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for asset in self.assets.iter().filter(|asset| asset.has_audio) {
            if !self.requested.insert((asset.id, -1)) {
                continue;
            }
            let services = Arc::clone(&self.services);
            let (project, id) = (self.project.id, asset.id);
            tasks.push(Task::perform(
                async move { services.waveform(project, id).await },
                move |result| Message::Waveform(id, result),
            ));
        }
        Task::batch(tasks)
    }

    fn fail(&mut self, error: &ServiceError, language: Language) {
        self.notice = Some(language.error(error));
    }

    fn accept_color(&mut self) -> Task<Message> {
        let command = self.inspected.as_ref().map(Inspected::chosen_color);
        command.map_or_else(Task::none, |command| self.apply(vec![command]))
    }

    fn unfold(&mut self, message: &Message) {
        match (message, &mut self.inspected) {
            (Message::Unfolded(section), Some(inspected)) => inspected.unfold(*section),
            (Message::Folded(fold), Some(inspected)) => inspected.fold(*fold),
            _ => {}
        }
    }

    fn inspecting(&mut self, message: &Message, language: Language) -> Task<Message> {
        match message {
            Message::Adjusting(property, value) => {
                if let Some(inspected) = &mut self.inspected {
                    inspected.set(*property, *value);
                }
            }
            Message::Adjusted(property) => {
                let command = self
                    .inspected
                    .as_ref()
                    .and_then(|inspected| inspected.command(*property, self.playhead));
                if let Some(command) = command {
                    return self.apply(vec![command]);
                }
                self.inspect();
            }
            Message::ColorMoved(color) => {
                if let Some(inspected) = &mut self.inspected {
                    inspected.set_color(*color);
                }
            }
            Message::ColorChosen(color) => {
                if let Some(inspected) = &mut self.inspected {
                    inspected.set_color(*color);
                }
                return self.accept_color();
            }
            Message::ColorAccepted => return self.accept_color(),
            Message::LutOpened => return Task::perform(choose_lut(), Message::LutChosen),
            Message::LutChosen(path) => {
                if let (Some(path), Some(inspected)) = (path, &self.inspected) {
                    let command = TimelineCommandDto::SetLut {
                        clip: inspected.clip,
                        lut: Some(LutDto {
                            path: path.to_string_lossy().into_owned(),
                            strength: 1.0,
                        }),
                    };
                    return self.apply(vec![command]);
                }
            }
            Message::ScopesToggled => {
                let watching = self.scopes.is_none();
                self.scopes = watching.then(Scopes::default);
                self.watch_scopes();
            }
            Message::CurveMoved(handles, group) => {
                if let Some(inspected) = &mut self.inspected {
                    inspected.set_curve(*handles, *group);
                }
            }
            Message::CurveAccepted(group) => {
                let inspected = self.inspected.as_ref();
                let curve = inspected.and_then(|inspected| inspected.drawn_curve(*group));
                let chosen = curve.map(|curve| Message::CurveChosen(curve, *group));
                return chosen.map_or_else(Task::none, |chosen| self.inspecting(&chosen, language));
            }
            Message::Unfolded(_) | Message::Folded(_) => self.unfold(message),
            Message::CurveChosen(curve, group) => {
                let commands = self
                    .inspected
                    .as_ref()
                    .map(|inspected| inspected.curves(*curve, *group, self.playhead));
                return commands.map_or_else(Task::none, |commands| self.apply(commands));
            }
            Message::FollowFace(clip) | Message::MaskFace(clip) => {
                let searching = language.pick("Buscando la cara…", "Looking for the face…");
                self.notice = Some(searching.into());
                let change = match message {
                    Message::MaskFace(_) => Change::MaskFace(*clip),
                    _ => Change::FollowFace(*clip),
                };
                return self.change(change);
            }
            Message::SaveBrand => {
                let Some(style) = self.inspected.as_ref().map(Inspected::text_style) else {
                    return Task::none();
                };
                let services = Arc::clone(&self.services);
                return Task::perform(
                    async move { services.save_brand(style).await },
                    Message::BrandSaved,
                );
            }
            Message::BrandSaved(Ok(())) => {
                let saved = language.pick(
                    "Los vídeos nuevos empezarán con este diseño.",
                    "New videos will start with this design.",
                );
                self.notice = Some(saved.into());
                return self.load_kit();
            }
            Message::JumpedTo(at) => self.seek_program(*at),
            _ => {}
        }
        Task::none()
    }

    pub(crate) fn update(&mut self, message: Message, language: Language) -> Task<Message> {
        self.watch.look_again();
        match message {
            Message::Loaded(Ok(timeline)) => return self.show(timeline),
            Message::Applied(result) => return self.applied(result, language),
            Message::Loaded(Err(error))
            | Message::Copied(_, Err(error))
            | Message::AssetsLoaded(Err(error))
            | Message::BrandLoaded(Err(error))
            | Message::BrandSaved(Err(error)) => {
                self.fail(&error, language);
            }
            Message::Copied(afterwards, Ok(content)) => return self.copied(afterwards, content),
            Message::MenuClosed => self.menu = None,
            Message::MenuAsked(area) => self.ask_menu(area),
            Message::NestedClosed => return self.close_nested(),
            Message::Chosen(choice) => return self.chosen(choice, language),
            Message::TimelineScrolled(offset) => self.lanes_offset = offset,
            Message::AssetsLoaded(Ok(assets)) => return self.show_assets(assets),
            Message::Thumbnail(asset, at, Ok(image)) => {
                let handle = Handle::from_rgba(image.width, image.height, image.rgba);
                self.thumbnails.insert((asset, at), handle);
                let timeline = self.timeline.as_deref();
                let scene = timeline.map(|timeline| self.scene(timeline, language));
                if scene.is_some_and(|scene| scene.shows_picture((asset, at), self.size.width)) {
                    self.cache.clear();
                }
            }
            Message::Waveform(asset, Ok(peaks)) => {
                self.waveforms.insert(asset, peaks);
                self.cache.clear();
            }
            Message::Gesture(gesture) => return self.gesture(gesture, language),
            Message::Shortcut(shortcut) => return self.shortcut(shortcut),
            Message::Edit(command) => return self.apply(vec![command]),
            Message::Branded(branded) => return self.change(Change::Branded(branded)),
            Message::BrandLoaded(Ok(kit)) => {
                self.kit = Arc::new(kit);
                self.inspect();
            }
            Message::Adjusting(..)
            | Message::Adjusted(_)
            | Message::ColorMoved(_)
            | Message::ColorChosen(_)
            | Message::ColorAccepted
            | Message::LutOpened
            | Message::LutChosen(_)
            | Message::ScopesToggled
            | Message::CurveChosen(..)
            | Message::CurveMoved(..)
            | Message::CurveAccepted(_)
            | Message::Unfolded(_)
            | Message::FollowFace(_)
            | Message::MaskFace(_)
            | Message::SaveBrand
            | Message::BrandSaved(Ok(()))
            | Message::JumpedTo(_) => return self.inspecting(&message, language),
            Message::TextTyped(value) => {
                if let Some(inspected) = &mut self.inspected {
                    inspected.text = Some(value);
                }
            }
            Message::TextAccepted => {
                let command = self.inspected.as_ref().and_then(|inspected| {
                    Some(TimelineCommandDto::SetText {
                        clip: inspected.clip,
                        text: inspected.text.clone()?,
                    })
                });
                return command.map_or_else(Task::none, |command| self.apply(vec![command]));
            }
            Message::TextEdited(action) => {
                if let Some(inspected) = &mut self.inspected {
                    inspected.write(action);
                }
            }
            Message::Captions(message) => return self.captions_changed(message, language),
            Message::ToolChosen(tool) => self.tool = tool,
            Message::SnappingToggled => self.snapping = !self.snapping,
            Message::ZoomChosen(zoom) => self.zoom_to(zoom, seconds(self.playhead)),
            Message::Transport(transport) => return self.transport(transport),
            Message::NoticeClosed => self.notice = None,
            Message::Web(event) => return self.web_event(event, language),
            Message::Voice(message) => return self.voice_changed(message, language),
            Message::Tools(message) => return self.tools_changed(message, language),
            Message::Rhythm(message) => return self.rhythm_changed(message, language),
            Message::Canvas(message) => return self.canvas_changed(message),
            Message::Sticker(event) => return self.sticker_changed(event, language),
            Message::UnnestAnswered(answer) => return self.unnest_answered(&answer),
            Message::Exchange(message) => return self.exchanged(message, language),
            Message::Posts(message) => return self.posts_changed(message, language),
            Message::Presets(message) => return self.preset_changed(message, language),
            Message::Montage(message) => return self.montage_changed(message, language),
            other => return self.work(other, language),
        }
        Task::none()
    }

    fn show_assets(&mut self, assets: Vec<AssetDto>) -> Task<Message> {
        self.names = assets
            .iter()
            .map(|asset| (asset.id, file_name(&asset.path)))
            .collect();
        self.assets = assets;
        self.cache.clear();
        Task::batch([
            self.load_pictures(),
            self.load_waveforms(),
            self.prepare_previews(),
        ])
    }

    fn load_presets(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::perform(async move { services.effect_presets().await }, |result| {
            Message::Presets(PresetMessage::Loaded(result))
        })
    }

    fn preset_changed(&mut self, message: PresetMessage, language: Language) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let loaded = |result| Message::Presets(PresetMessage::Loaded(result));
        match message {
            PresetMessage::Loaded(Ok(known)) => {
                self.presets = Presets {
                    known,
                    name: String::new(),
                };
            }
            PresetMessage::Loaded(Err(error)) => self.fail(&error, language),
            PresetMessage::Named(name) => self.presets.name = name,
            PresetMessage::Save(clip) => {
                let (project, name) = (self.project.id, self.presets.name.clone());
                let saved = async move {
                    services.save_effect_preset(project, clip, name).await?;
                    services.effect_presets().await
                };
                return Task::perform(saved, loaded);
            }
            PresetMessage::Forget(name) => {
                let forgotten = async move {
                    services.forget_effect_preset(name).await?;
                    services.effect_presets().await
                };
                return Task::perform(forgotten, loaded);
            }
        }
        if let Some(inspected) = &mut self.inspected {
            inspected.set_presets(self.presets.clone());
        }
        Task::none()
    }

    fn web_event(&mut self, event: web::Event, language: Language) -> Task<Message> {
        if matches!(event, web::Event::Shown(_)) {
            self.captions.is_open = false;
        }
        match event {
            web::Event::Adding(started) => return Task::done(Message::JobStarted(started)),
            web::Event::CopyCredits => return self.credits(web::Event::CreditsReady),
            web::Event::CreditsReady(Ok(credits)) => {
                let written = web::credits_text(&credits, language);
                let told = if written.is_some() {
                    language.pick(
                        "Créditos copiados. Pégalos en el texto de la publicación.",
                        "Credits copied. Paste them in the text of your post.",
                    )
                } else {
                    language.pick(
                        "En la línea de tiempo no hay material de internet.",
                        "There is no material from the internet in the timeline.",
                    )
                };
                self.notice = Some(told.into());
                return written.map_or_else(Task::none, iced::clipboard::write);
            }
            web::Event::Exported(Ok(credits)) => {
                if let Some(duty) = web::export_duty(&credits, language) {
                    let done = self.notice.take().unwrap_or_default();
                    self.notice = Some(format!("{done}. {duty}"));
                    self.duty = Some(duty);
                }
            }
            web::Event::CreditsReady(Err(error)) | web::Event::Exported(Err(error)) => {
                self.fail(&error, language);
            }
            other => {
                let updated = self
                    .web
                    .update(other, &self.services, self.project.id, language);
                return updated.map(Message::Web);
            }
        }
        Task::none()
    }

    fn credits(&self, then: fn(Result<Vec<CreditDto>>) -> web::Event) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(async move { services.credits(id).await }, move |found| {
            Message::Web(then(found))
        })
    }

    fn captions_changed(
        &mut self,
        message: captions::Message,
        language: Language,
    ) -> Task<Message> {
        self.captions.update(&message);
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        match message {
            captions::Message::Accepted(clip) => {
                let timeline = self.timeline.clone();
                let accepted = timeline.map(|timeline| self.captions.accepted(&timeline, clip));
                match accepted.flatten() {
                    Some(commands) if commands.is_empty() => {}
                    Some(commands) => return self.apply(commands),
                    None => {
                        let wrong = language.pick(
                            "Ese tiempo no es válido. Escribe minutos y segundos, como 01:05.20.",
                            "That time is not valid. Write minutes and seconds, like 01:05.20.",
                        );
                        self.notice = Some(wrong.into());
                    }
                }
            }
            captions::Message::Do(command) => return self.apply(vec![command]),
            captions::Message::JumpedTo(at) => self.seek_program(at),
            captions::Message::Import => {
                return Task::perform(captions::choose_file(), |path| {
                    Message::Captions(captions::Message::Chosen(path))
                });
            }
            captions::Message::Chosen(Some(path)) => {
                let path = path.to_string_lossy().into_owned();
                return Task::perform(
                    async move { services.import_subtitles(id, path).await },
                    |found| Message::Captions(captions::Message::Imported(found)),
                );
            }
            captions::Message::Imported(Ok(found)) => {
                self.notice = Some(captions::imported(&found, language));
                self.captions.is_open = true;
                return self.reload();
            }
            captions::Message::Export => {
                return Task::perform(captions::choose_output(self.project.name.clone()), |path| {
                    Message::Captions(captions::Message::SavedAs(path))
                });
            }
            captions::Message::SavedAs(Some(path)) => {
                let path = path.to_string_lossy().into_owned();
                return Task::perform(
                    async move { services.export_subtitles(id, path, true).await },
                    |saved| Message::Captions(captions::Message::Exported(saved)),
                );
            }
            captions::Message::Exported(Ok(path)) => {
                let saved = language.pick("Subtítulos guardados en", "Captions saved to");
                self.notice = Some(format!("{saved} {path}"));
            }
            captions::Message::Imported(Err(error)) | captions::Message::Exported(Err(error)) => {
                self.fail(&error, language);
            }
            _ => {}
        }
        Task::none()
    }

    fn dictate(&mut self, target: Prompt) -> Task<Message> {
        let services = Arc::clone(&self.services);
        match self.dictating {
            None => {
                self.services.pause();
                self.dictating = Some(Dictating::Listening(target));
                Task::perform(
                    async move { services.start_dictation().await },
                    Message::DictationStarted,
                )
            }
            Some(Dictating::Listening(current)) if current == target => {
                self.dictating = Some(Dictating::Writing(target));
                Task::perform(
                    async move { services.finish_dictation().await },
                    move |result| Message::Dictated(target, result),
                )
            }
            Some(_) => Task::none(),
        }
    }

    fn dictated(&mut self, target: Prompt, text: &str) {
        let written = match target {
            Prompt::Brief => &mut self.brief,
            Prompt::Request => &mut self.request,
        };
        if !written.trim().is_empty() && !text.is_empty() {
            written.push(' ');
        }
        written.push_str(text);
    }

    pub(crate) fn stop_listening(&mut self) -> Task<Message> {
        self.surface.watch_colors(false);
        let saved = self
            .voice
            .flush(&self.services, self.project.id)
            .map(Message::Voice);
        let posts = self
            .posts
            .flush(&self.services, self.project.id)
            .map(Message::Posts);
        let saved = Task::batch([saved, posts, self.stop_comparing()]);
        if self.dictating.take().is_none() {
            return saved;
        }
        let services = Arc::clone(&self.services);
        let quiet = Task::perform(async move { services.cancel_dictation().await }, |()| {
            Message::Ignored
        });
        Task::batch([saved, quiet])
    }

    fn voice_changed(&mut self, message: voice::Message, language: Language) -> Task<Message> {
        let project = self.project.id;
        match message {
            voice::Message::Loaded(Ok(script)) => self.voice.show(&script),
            voice::Message::Loaded(Err(error)) => self.fail(&error, language),
            voice::Message::Write => {
                let brief = self.brief();
                return self.ask(AiRequestDto::Script { brief });
            }
            voice::Message::Edited(action) => {
                self.voice.edit(action);
                return self.voice.save(&self.services, project).map(Message::Voice);
            }
            voice::Message::Saved(result) => {
                if let Err(error) = result {
                    self.fail(&error, language);
                }
                return self
                    .voice
                    .saved(&self.services, project)
                    .map(Message::Voice);
            }
            voice::Message::CopyScript => {
                self.notice = Some(language.pick("Guion copiado.", "Script copied.").into());
                return iced::clipboard::write(self.voice.written().script);
            }
            voice::Message::CopyPrompt => {
                let copied = language.pick(
                    "Prompt copiado. Pégalo en tu IA de voz.",
                    "Prompt copied. Paste it into your voice AI.",
                );
                self.notice = Some(copied.into());
                return iced::clipboard::write(self.voice.written().prompt(language.into()));
            }
            voice::Message::ChooseFile => {
                return Task::perform(voice::choose_file(), voice::Message::FileChosen)
                    .map(Message::Voice);
            }
            voice::Message::FileChosen(None) => {}
            voice::Message::FileChosen(Some(path)) => {
                let (services, at) = (Arc::clone(&self.services), self.playhead);
                let path = path.to_string_lossy().into_owned();
                return Task::perform(
                    async move { services.attach_voice(project, path, at).await },
                    Message::JobStarted,
                );
            }
        }
        Task::none()
    }

    fn posts_changed(&mut self, message: posts::Message, language: Language) -> Task<Message> {
        let project = self.project.id;
        let told = match message {
            posts::Message::Loaded(Ok(posts)) => {
                self.posts.show_all(posts);
                return Task::none();
            }
            posts::Message::Loaded(Err(error)) | posts::Message::CreditsReady(Err(error)) => {
                self.fail(&error, language);
                return Task::none();
            }
            posts::Message::Write => {
                let (platform, language) = self.posts.target();
                return self.ask(AiRequestDto::Post { platform, language });
            }
            posts::Message::Saved(result) => {
                if let Err(error) = result {
                    self.fail(&error, language);
                }
                let next = self.posts.saved(&self.services, project);
                return next.map(Message::Posts);
            }
            posts::Message::CopyTitle => (
                self.posts.copied_title(),
                language.pick("Título copiado.", "Title copied.").into(),
            ),
            posts::Message::CopyText => {
                let services = Arc::clone(&self.services);
                return Task::perform(
                    async move { services.credits(project).await },
                    posts::Message::CreditsReady,
                )
                .map(Message::Posts);
            }
            posts::Message::CreditsReady(Ok(credits)) => self.posts.copied_text(&credits, language),
            change => {
                self.posts.edit(change);
                return self.posts.save(&self.services, project).map(Message::Posts);
            }
        };
        self.notice = Some(told.1);
        iced::clipboard::write(told.0)
    }

    fn microphone(&self, target: Prompt, language: Language) -> Element<'_, Message> {
        let (label, active, ready) = match self.dictating {
            Some(Dictating::Listening(current)) if current == target => {
                (language.pick("■ Parar", "■ Stop"), true, true)
            }
            Some(Dictating::Writing(current)) if current == target => {
                (language.pick("Escribiendo…", "Writing…"), false, false)
            }
            other => (language.pick("Dictar", "Dictate"), false, other.is_none()),
        };
        button(text(label).size(11))
            .padding([2, 8])
            .style(style::toggle(active))
            .on_press_maybe(ready.then_some(Message::Dictate(target)))
            .into()
    }

    fn source_changed(&mut self, message: &Message, language: Language) -> Task<Message> {
        match message {
            Message::SourceOpened(asset) => {
                let found = self.assets.iter().find(|found| found.id == *asset);
                if let Some(asset) = found {
                    self.source = Some(Source::new(asset, STILL_SECONDS * TICKS_PER_SECOND));
                    self.watch_source(true, language);
                    return self.stop_comparing();
                }
            }
            Message::ViewChosen(source) => self.watch_source(*source, language),
            Message::SourceScrubbed(at) => {
                self.services.pause();
                self.seek(to_ticks(*at));
            }
            Message::Marked(mark) => {
                if let Some(source) = &mut self.source {
                    source.mark(*mark);
                }
            }
            Message::PlaceSource(mode) => return self.place_source(*mode),
            Message::RecordingChosen(asset) => {
                match self.recordings.iter().position(|chosen| chosen == asset) {
                    Some(index) => drop(self.recordings.remove(index)),
                    None => self.recordings.push(*asset),
                }
            }
            Message::RecordingsCleared => self.recordings.clear(),
            Message::CreateMulticam => return self.create_multicam(),
            Message::Stabilise(clip, percent) => return self.stabilise(*clip, *percent),
            Message::CameraChosen(camera) => return self.shortcut(Shortcut::Camera(*camera)),
            _ => {}
        }
        Task::none()
    }

    fn stabilise(&self, clip: Uuid, percent: f32) -> Task<Message> {
        let (services, id) = (Arc::clone(&self.services), self.project.id);
        Task::perform(
            async move { services.stabilise(id, clip, percent).await },
            Message::JobStarted,
        )
    }

    fn create_multicam(&mut self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let (id, recordings) = (self.project.id, std::mem::take(&mut self.recordings));
        Task::perform(
            async move { services.create_multicam(id, recordings).await },
            Message::JobStarted,
        )
    }

    fn ask_formats(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::perform(async move { services.export_formats().await }, |working| {
            Message::Delivery(delivery::Message::Working(working))
        })
    }

    fn answer_replace(&mut self, answer: Option<bool>) -> Task<Message> {
        let exporting = self.exporting.as_mut();
        let asked = exporting.and_then(|exporting| exporting.unconfirmed.take());
        let Some((mut options, replaces)) = asked.zip(answer) else {
            return Task::none();
        };
        options.settings.replaces_subtitles = replaces;
        self.send_export(options)
    }

    fn send_export(&mut self, options: ExportDto) -> Task<Message> {
        if let Some(platform) = options.platform {
            self.posts.choose(platform);
        }
        let exporting = self.exporting.take();
        self.exporting = exporting.filter(|exporting| exporting.delivery.stays_open);
        let name = file_name(&options.output);
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(
            async move { services.export(id, options).await },
            move |started| Message::ExportStarted(name.clone(), started),
        )
    }

    fn export(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ShowExport(shown) => {
                self.rhythm.close();
                let current = self.timeline.as_ref().and_then(|timeline| {
                    let size = (timeline.width, timeline.height);
                    FormatDto::ALL
                        .into_iter()
                        .find(|format| format.size() == size)
                });
                self.exporting = shown.then(|| Exporting {
                    is_own_shape: current.is_none(),
                    delivery: Delivery::between(
                        self.montage
                            .range()
                            .filter(|_| self.toolbox.shows("export.range")),
                    ),
                    formats: current.into_iter().collect(),
                    social_loudness: true,
                    platform: None,
                    subtitles: SubtitleOutputDto::default(),
                    unconfirmed: None,
                });
                if shown {
                    return self.ask_formats();
                }
            }
            Message::Delivery(message) => {
                if let Some(exporting) = &mut self.exporting {
                    exporting.delivery.update(message, self.playhead);
                }
            }
            Message::FormatToggled(format) => {
                if let Some(exporting) = &mut self.exporting {
                    exporting.toggle_format(format);
                }
            }
            Message::PlatformToggled(platform) => {
                if let Some(exporting) = &mut self.exporting {
                    exporting.toggle(platform);
                }
            }
            Message::SubtitlesChosen(subtitles) => {
                if let Some(exporting) = &mut self.exporting {
                    exporting.subtitles = subtitles;
                }
            }
            Message::LoudnessToggled => {
                if let Some(exporting) = &mut self.exporting {
                    exporting.social_loudness = !exporting.social_loudness;
                }
            }
            Message::ChooseExport => {
                let Some(exporting) = &self.exporting else {
                    return Task::none();
                };
                let platform = exporting.platform;
                let file = exporting.delivery.file();
                let suffix = platform.map_or_else(String::new, |platform| {
                    format!("-{}", platform.preset().slug)
                });
                let extension = file.extension();
                let mut name = format!("{}{suffix}", suggested(&self.project.name));
                if !extension.is_empty() {
                    name = format!("{name}.{extension}");
                }
                return Task::perform(choose_output(name, extension), Message::ExportChosen);
            }
            Message::ExportChosen(Some(path)) => {
                let duration = self.duration();
                let has_captions = self.timeline.as_deref().is_some_and(captions::has_any);
                let Some(exporting) = &mut self.exporting else {
                    return Task::none();
                };
                let options = ExportDto {
                    output: path.to_string_lossy().into_owned(),
                    formats: exporting.formats.clone(),
                    settings: exporting.delivery.settings(self.playhead, duration),
                    social_loudness: exporting.social_loudness,
                    platform: exporting.platform,
                    subtitles: exporting.subtitles,
                };
                let beside = options.replaceable_subtitles();
                if beside.is_some_and(|path| has_captions && path.exists()) {
                    exporting.unconfirmed = Some(options);
                    return Task::none();
                }
                return self.send_export(options);
            }
            Message::ReplaceAnswered(answer) => return self.answer_replace(answer),
            Message::ExportStarted(name, started) => {
                if let Ok(job) = &started {
                    self.outputs.insert(*job, name);
                }
                return Task::done(Message::JobStarted(started));
            }
            _ => {}
        }
        Task::none()
    }

    fn work(&mut self, message: Message, language: Language) -> Task<Message> {
        match message {
            Message::Coloring(message) => return self.coloring_changed(message, language),
            Message::ChooseFiles => {
                return Task::perform(choose_files(), Message::FilesChosen);
            }
            Message::FilesChosen(files) => return self.import(&files),
            Message::Place(asset, mode) => return self.place(asset, mode),
            Message::PanelResized(event) => self.panels.resize(event.split, event.ratio),
            Message::AddTitle => {
                return self.add_title(self.playhead, language);
            }
            Message::AddTrack(kind) => {
                return self.apply(vec![TimelineCommandDto::AddTrack { kind }]);
            }
            Message::Examples(message) => {
                let changed = self.examples.update(&self.services, message);
                return changed.map(Message::Examples);
            }
            Message::BriefTyped(value) => self.brief = value,
            Message::MinimumChosen(value) => {
                self.limits = (value, self.limits.1.max(value + 5));
            }
            Message::MaximumChosen(value) => {
                self.limits = (self.limits.0.min(value.saturating_sub(5)), value);
            }
            Message::Generate => {
                let brief = self.brief();
                return self.ask(AiRequestDto::Draft { brief });
            }
            Message::ConsentSaved(Ok(())) => {
                return self
                    .asked
                    .take()
                    .map_or_else(Task::none, |asked| self.ask(asked));
            }
            Message::OutboundReady(Ok(outbound)) => self.outbound = Some(outbound),
            Message::ConsentAnswered(granted) => {
                self.outbound = None;
                if granted {
                    let services = Arc::clone(&self.services);
                    return Task::perform(
                        async move { services.set_cloud_consent(true).await },
                        Message::ConsentSaved,
                    );
                }
                self.give_request_back();
            }
            Message::RequestTyped(value) => self.request = value,
            Message::Dictate(target) => return self.dictate(target),
            Message::DictationStarted(Ok(())) | Message::PreviewStarted(Ok(None)) => {}
            Message::Dictated(target, Ok(text)) => {
                self.dictating = None;
                self.dictated(target, &text);
            }
            Message::DictationStarted(Err(error)) | Message::Dictated(_, Err(error)) => {
                self.dictating = None;
                self.fail(&error, language);
            }
            Message::Refine => {
                let request = std::mem::take(&mut self.request);
                self.replies.push(format!("› {request}"));
                return self.ask(match self.montage.limit.clone() {
                    Some(limit) => AiRequestDto::ChangeWithin { request, limit },
                    None => AiRequestDto::Change { request },
                });
            }
            Message::ShowExport(_)
            | Message::FormatToggled(_)
            | Message::LoudnessToggled
            | Message::SubtitlesChosen(_)
            | Message::PlatformToggled(_)
            | Message::ChooseExport
            | Message::ExportStarted(..)
            | Message::Delivery(_)
            | Message::ReplaceAnswered(_)
            | Message::ExportChosen(Some(_)) => return self.export(message),
            Message::JobStarted(Ok(job)) | Message::PreviewStarted(Ok(Some(job))) => {
                return self.watch(job);
            }
            Message::JobStarted(Err(ServiceError::ConsentRequired)) => return self.ask_consent(),
            Message::JobStarted(Err(error)) => {
                self.give_request_back();
                self.fail(&error, language);
                return self.load_tools();
            }
            Message::PreviewStarted(Err(error))
            | Message::OutboundReady(Err(error))
            | Message::ConsentSaved(Err(error)) => self.fail(&error, language),
            Message::JobChanged(status) => return self.job_changed(status, language),
            Message::CancelJob(job) => {
                let services = Arc::clone(&self.services);
                return Task::perform(async move { services.cancel(job).await }, |_| {
                    Message::Ignored
                });
            }
            other => return self.source_changed(&other, language),
        }
        Task::none()
    }

    fn give_request_back(&mut self) {
        if let Some(AiRequestDto::Change { request } | AiRequestDto::ChangeWithin { request, .. }) =
            &self.asked
            && self.request.is_empty()
        {
            self.request.clone_from(request);
        }
    }

    fn ask_consent(&mut self) -> Task<Message> {
        let Some(asked) = self.asked.clone() else {
            return Task::none();
        };
        self.selection.clear();
        self.inspect();
        self.cache.clear();
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(
            async move { services.preview_outbound(id, asked).await },
            Message::OutboundReady,
        )
    }

    fn prepare_previews(&mut self) -> Task<Message> {
        let new: Vec<_> = self
            .assets
            .iter()
            .map(|asset| asset.id)
            .filter(|id| self.prepared.insert(*id))
            .collect();
        let project = self.project.id;
        Task::batch(new.into_iter().map(|asset| {
            let services = Arc::clone(&self.services);
            Task::perform(
                async move { services.prepare_preview(project, asset).await },
                Message::PreviewStarted,
            )
        }))
    }

    fn import(&self, files: &[PathBuf]) -> Task<Message> {
        if files.is_empty() {
            return Task::none();
        }
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        let files = files
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        Task::perform(
            async move { services.import(id, files).await },
            Message::JobStarted,
        )
    }

    fn brief(&self) -> BriefDto {
        BriefDto {
            text: self.brief.clone(),
            min_seconds: self.limits.0,
            max_seconds: self.limits.1,
            example: self.examples.choice(),
        }
    }

    fn ask(&mut self, request: AiRequestDto) -> Task<Message> {
        self.asked = Some(request.clone());
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(
            async move {
                match request {
                    AiRequestDto::Draft { brief } => services.generate_draft(id, brief).await,
                    AiRequestDto::Change { request } => services.refine(id, request).await,
                    AiRequestDto::ChangeWithin { request, limit } => {
                        services.refine_within(id, request, limit).await
                    }
                    AiRequestDto::Script { brief } => services.write_script(id, brief).await,
                    AiRequestDto::Post { platform, language } => {
                        services.write_post(id, platform, language).await
                    }
                }
            },
            Message::JobStarted,
        )
    }

    fn watch(&self, job: JobId) -> Task<Message> {
        let services = Arc::clone(&self.services);
        Task::future(async move { services.watch(job).await }).then(|updates| match updates {
            Ok(updates) => Task::stream(updates).map(Message::JobChanged),
            Err(error) => Task::done(Message::JobStarted(Err(error))),
        })
    }

    fn job_changed(&mut self, status: JobStatusDto, language: Language) -> Task<Message> {
        self.jobs.retain(|job| job.id != status.id);
        if status.kind == JobKind::Draft && matches!(status.state, JobState::Succeeded { .. }) {
            let suggested = self.toolbox.suggest(&self.services, self.project.id);
            let done = self.job_finished(status, language);
            return Task::batch([done, suggested.map(Message::Tools)]);
        }
        let placed = self.sticker_imported(&status);
        Task::batch([self.job_finished(status, language), placed])
    }

    fn job_finished(&mut self, status: JobStatusDto, language: Language) -> Task<Message> {
        match status.state {
            JobState::Queued | JobState::Running { .. } => self.jobs.push(status),
            JobState::Failed { .. } | JobState::Cancelled => {
                if status.kind == JobKind::Refinement {
                    self.give_request_back();
                }
                if let JobState::Failed { error } = status.state {
                    self.fail(&error, language);
                }
            }
            JobState::Succeeded { outcome } => return self.job_done(outcome, language),
        }
        Task::none()
    }

    fn job_done(&mut self, outcome: JobOutcome, language: Language) -> Task<Message> {
        match outcome {
            JobOutcome::AssetsImported { assets } => {
                let mut tasks = vec![self.load_assets()];
                for asset in assets {
                    let services = Arc::clone(&self.services);
                    let id = self.project.id;
                    tasks.push(Task::perform(
                        async move { services.analyze(id, asset).await },
                        Message::JobStarted,
                    ));
                }
                Task::batch(tasks)
            }
            JobOutcome::PreviewPrepared { .. } | JobOutcome::ExampleAdded { .. } => Task::none(),
            JobOutcome::AssetAnalyzed { .. } => self.load_assets(),
            JobOutcome::TimelineEdited { summary, .. } => {
                self.replies.push(summary);
                self.asked = None;
                self.montage.limit = None;
                Task::batch([self.reload(), self.load_tools()])
            }
            JobOutcome::ScriptWritten { voice } => {
                self.voice.show(&voice);
                Task::none()
            }
            JobOutcome::PostWritten { post } => {
                self.posts.show(post);
                Task::none()
            }
            JobOutcome::VoiceAttached {
                without_captions, ..
            } => {
                self.notice = Some(voice::attached(without_captions.as_ref(), language));
                Task::batch([self.load_assets(), self.reload()])
            }

            JobOutcome::MulticamCreated { cameras } => {
                let ready = if cameras > 1 {
                    language.pick(
                        "Cámaras sincronizadas al final del montaje. Pulsa 1, 2, 3… para elegir cuál se ve.",
                        "Cameras aligned at the end of the timeline. Press 1, 2, 3… to choose which one is shown.",
                    )
                } else {
                    language.pick(
                        "Vídeo y sonido sincronizados al final del montaje.",
                        "Picture and sound aligned at the end of the timeline.",
                    )
                };
                self.notice = Some(ready.into());
                self.reload()
            }
            JobOutcome::Stabilised { is_too_shaky } => {
                self.notice = Some(crate::inspector::steadied(is_too_shaky, language).into());
                self.reload()
            }
            JobOutcome::Exported { paths } => {
                let label = language.pick("Exportado en", "Exported to");
                self.notice = Some(format!("{label} {}", paths.join(" · ")));
                self.examples.ask_rating();
                let examples = Examples::load(&self.services).map(Message::Examples);
                Task::batch([self.credits(web::Event::Exported), examples])
            }
        }
    }

    fn place(&mut self, asset: Uuid, mode: PlaceMode) -> Task<Message> {
        let Some(asset) = self.assets.iter().find(|found| found.id == asset) else {
            return Task::none();
        };
        let whole = Source::new(asset, STILL_SECONDS * TICKS_PER_SECOND);
        self.place_range(&whole, mode)
    }

    fn place_source(&mut self, mode: PlaceMode) -> Task<Message> {
        self.source
            .clone()
            .filter(|_| self.watching_source())
            .map_or_else(Task::none, |source| self.place_range(&source, mode))
    }

    fn watch_source(&mut self, source: bool, language: Language) {
        self.services.pause();
        let project = self.project.id;
        let (opened, position) = match &self.source {
            Some(chosen) if source => (
                self.services.open_source(project, chosen.asset),
                chosen.position,
            ),
            _ => (self.open_program(), self.playhead),
        };
        match opened {
            Ok(()) => {
                self.viewer = if source && self.source.is_some() {
                    Viewer::Source
                } else {
                    Viewer::Program
                };
                self.services.seek(position);
            }
            Err(error) => self.fail(&error, language),
        }
    }

    const fn watching_source(&self) -> bool {
        matches!(self.viewer, Viewer::Source)
    }

    const fn position(&self) -> i64 {
        match &self.source {
            Some(source) if self.watching_source() => source.position,
            _ => self.playhead,
        }
    }

    fn seek(&mut self, to: i64) {
        let watching = self.watching_source();
        match &mut self.source {
            Some(source) if watching => {
                source.position = to.clamp(0, source.duration);
                self.services.seek(source.position);
            }
            _ => self.seek_program(to),
        }
    }

    fn seek_program(&mut self, to: i64) {
        let end = self
            .timeline
            .as_ref()
            .map_or(0, |timeline| timeline.duration_ticks);
        self.playhead = to.clamp(0, end);
        if !self.watching_source() {
            self.services.seek(self.playhead);
        }
    }

    fn transport(&mut self, transport: Transport) -> Task<Message> {
        self.shortcut(match transport {
            Transport::Start => Shortcut::Start,
            Transport::PreviousFrame => Shortcut::Frames(-1),
            Transport::PlayPause => Shortcut::PlayPause,
            Transport::NextFrame => Shortcut::Frames(1),
            Transport::End => Shortcut::End,
        })
    }

    fn zoom_to(&mut self, zoom: f32, around: f32) {
        let offset = (around - self.scroll) * self.zoom;
        self.zoom = zoom.clamp(0.5, 1200.0);
        self.scroll = (around - offset / self.zoom).max(0.0);
        self.cache.clear();
    }

    fn gesture(&mut self, gesture: Gesture, language: Language) -> Task<Message> {
        match gesture {
            Gesture::Scrub(at) => {
                if self.watching_source() {
                    self.watch_source(false, language);
                }
                self.seek_program(at);
            }
            Gesture::Choose(clips) => {
                self.selection = self.with_groups(&clips.into_iter().collect());
                self.inspect();
                self.cache.clear();
            }
            Gesture::Cut { clip, at } => {
                return self.apply(vec![TimelineCommandDto::Split { clip, at_ticks: at }]);
            }
            Gesture::Move {
                clips,
                delta,
                track,
                insert,
            } => {
                return self.apply(vec![TimelineCommandDto::Move {
                    clips,
                    delta_ticks: delta,
                    track,
                    mode: if insert {
                        PlaceMode::Insert
                    } else {
                        PlaceMode::Overwrite
                    },
                }]);
            }
            Gesture::Trim {
                clip,
                edge,
                delta,
                style,
            } => {
                return self.apply(vec![TimelineCommandDto::Trim {
                    clip,
                    edge,
                    delta_ticks: delta,
                    style,
                }]);
            }
            Gesture::Slide { clip, delta } => {
                return self.apply(vec![TimelineCommandDto::Slide {
                    clip,
                    delta_ticks: delta,
                }]);
            }
            Gesture::Slip { clip, delta } => {
                return self.apply(vec![TimelineCommandDto::Slip {
                    clip,
                    delta_ticks: delta,
                }]);
            }
            Gesture::Zoom { factor, around } => {
                let at = self.scroll + around / self.zoom;
                self.zoom_to(self.zoom * factor, at);
            }
            Gesture::Scroll(to) => {
                self.scroll = to.max(0.0);
                self.cache.clear();
            }
            Gesture::Toggle(track, switch) => return self.toggle(track, switch),
            Gesture::Menu(spot, at) => self.open_menu(spot, at),
            Gesture::Open(clip) => return self.open_nested(clip),
        }
        Task::none()
    }

    fn toggle(&mut self, id: Uuid, switch: Switch) -> Task<Message> {
        let found = self
            .timeline
            .as_ref()
            .and_then(|timeline| timeline.tracks.iter().find(|track| track.id == id));
        let Some(track) = found else {
            return Task::none();
        };
        let flip = |wanted: Switch, value: bool| value ^ (wanted == switch);
        self.apply(vec![TimelineCommandDto::SetTrack {
            track: id,
            locked: flip(Switch::Lock, track.locked),
            muted: flip(Switch::Mute, track.muted),
            solo: flip(Switch::Solo, track.solo),
            hidden: flip(Switch::Hide, track.hidden),
            gain_db: track.gain_db,
            effects: track.effects,
        }])
    }

    fn selected(&self) -> Vec<Uuid> {
        self.selection.iter().copied().collect()
    }

    pub(crate) fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        let frame = self
            .timeline
            .as_ref()
            .map_or(TICKS_PER_SECOND / 30, |timeline| timeline.frame_ticks);
        match shortcut {
            Shortcut::PlayPause if self.playing => self.services.pause(),
            Shortcut::PlayPause | Shortcut::Play => self.services.play(),
            Shortcut::Pause => self.services.pause(),
            Shortcut::Back => self.seek(self.position() - TICKS_PER_SECOND),
            Shortcut::Frames(count) => {
                self.services.pause();
                self.seek(self.position() + count * frame);
            }
            Shortcut::PreviousEdit => {
                let at = self.edits().filter(|edit| *edit < self.playhead).max();
                self.seek_program(at.unwrap_or(0));
            }
            Shortcut::NextEdit => {
                let at = self.edits().filter(|edit| *edit > self.playhead).min();
                self.seek_program(at.unwrap_or(i64::MAX));
            }
            Shortcut::Start => self.seek(0),
            Shortcut::End => self.seek(i64::MAX),
            Shortcut::SelectTool => self.tool = Tool::Select,
            Shortcut::BladeTool => self.tool = Tool::Blade,
            Shortcut::Snapping => self.snapping = !self.snapping,
            Shortcut::ZoomIn => self.zoom_to(self.zoom * 1.4, seconds(self.playhead)),
            Shortcut::ZoomOut => self.zoom_to(self.zoom / 1.4, seconds(self.playhead)),
            Shortcut::ZoomFit => {
                let length = self
                    .timeline
                    .as_ref()
                    .map_or(1.0, |timeline| seconds(timeline.duration_ticks).max(1.0));
                self.scroll = 0.0;
                self.zoom_to((self.size.width - HEADER - 60.0) / length, 0.0);
            }
            Shortcut::Dismiss if self.menu.is_some() => self.menu = None,
            Shortcut::Dismiss if self.toolbox.spot().is_some() => self.toolbox.close(),
            Shortcut::Dismiss if self.montage.panel.is_some() => self.montage.panel = None,
            Shortcut::Dismiss if self.exporting.is_some() => self.exporting = None,
            Shortcut::Dismiss if self.rhythm.close() => {}
            Shortcut::Dismiss if self.canvas.take().is_some() => {}
            Shortcut::Dismiss if self.unnesting.take().is_some() => {}
            Shortcut::Dismiss if self.outbound.is_some() => self.outbound = None,
            Shortcut::Dismiss => {
                self.selection.clear();
                self.inspect();
                self.cache.clear();
            }
            Shortcut::Copy => return self.copy(Afterwards::Nothing),
            Shortcut::Cut => return self.copy(Afterwards::Remove),
            Shortcut::Duplicate => return self.duplicate(),
            Shortcut::Paste => return self.paste(self.playhead, PlaceMode::Overwrite),
            Shortcut::SelectAll => {
                self.selection = self
                    .clips()
                    .filter(|(track, _)| !track.locked)
                    .map(|(_, clip)| clip.id)
                    .collect();
                self.inspect();
                self.cache.clear();
            }
            Shortcut::Mark(mark) if self.watching_source() => {
                if let Some(source) = &mut self.source {
                    source.mark(mark);
                }
            }
            Shortcut::Mark(mark) => self.mark_program(mark),
            Shortcut::Place(mode) => return self.place_source(mode),
            Shortcut::Undo => return self.change(Change::Undo),
            Shortcut::Redo => return self.change(Change::Redo),
            Shortcut::Clip(step) => return self.step_to_clip(step),
            Shortcut::PasteSettings if self.clipboard.is_some() => {
                let panel = montage::Message::PanelChosen(Some(montage::Panel::Paste));
                self.montage.update(panel);
            }
            Shortcut::Lift | Shortcut::Extract => {
                return self.clear_marked(shortcut == Shortcut::Extract);
            }
            Shortcut::MatchFrame => return self.find_match(),
            Shortcut::Freeze => return self.freeze_here(),
            other => return self.edit_shortcut(other),
        }
        Task::none()
    }

    fn edit_shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        let at_ticks = self.playhead;
        let command = match shortcut {
            Shortcut::Split => {
                let under: Vec<_> = self
                    .clips()
                    .filter(|(track, clip)| !track.locked && crosses(clip, at_ticks))
                    .map(|(_, clip)| clip)
                    .collect();
                let chosen = under
                    .iter()
                    .find(|clip| self.selection.contains(&clip.id))
                    .map(|clip| TimelineCommandDto::Split {
                        clip: clip.id,
                        at_ticks,
                    });
                if under.is_empty() {
                    None
                } else {
                    Some(chosen.unwrap_or(TimelineCommandDto::SplitAll { at_ticks }))
                }
            }
            Shortcut::SplitAll => Some(TimelineCommandDto::SplitAll { at_ticks }),
            Shortcut::TrimStart | Shortcut::TrimEnd => {
                self.trim_to_playhead(shortcut == Shortcut::TrimStart)
            }
            Shortcut::Remove | Shortcut::RippleRemove => {
                (!self.selection.is_empty()).then(|| TimelineCommandDto::RemoveClips {
                    clips: self.selected(),
                    ripple: shortcut == Shortcut::RippleRemove,
                })
            }
            Shortcut::Marker => Some(TimelineCommandDto::AddMarker {
                at_ticks,
                label: String::new(),
            }),
            Shortcut::Disable => {
                let enabled = self
                    .clips()
                    .any(|(_, clip)| self.selection.contains(&clip.id) && !clip.disabled);
                (!self.selection.is_empty()).then(|| TimelineCommandDto::SetDisabled {
                    clips: self.selected(),
                    disabled: enabled,
                })
            }
            Shortcut::Group if self.selection.len() > 1 => {
                let clips = self.selected();
                let grouped = self.clips().any(|(_, clip)| {
                    self.selection.contains(&clip.id) && clip.details.group.is_some()
                });
                Some(if grouped {
                    MontageDto::Ungroup { clips }.into()
                } else {
                    MontageDto::Group { clips }.into()
                })
            }
            Shortcut::Camera(camera) if !self.watching_source() => self
                .timeline
                .as_ref()
                .and_then(|timeline| multicam::switch(timeline, at_ticks, camera)),
            _ => None,
        };
        command.map_or_else(Task::none, |command| self.apply(vec![command]))
    }

    fn trim_to_playhead(&self, start: bool) -> Option<TimelineCommandDto> {
        let at = self.playhead;
        let candidates: Vec<_> = self
            .clips()
            .filter(|(track, clip)| {
                !track.locked && track.kind != TrackType::Caption && crosses(clip, at)
            })
            .map(|(_, clip)| clip)
            .collect();
        let clip = candidates
            .iter()
            .find(|clip| self.selection.contains(&clip.id))
            .or_else(|| candidates.first())?;
        Some(TimelineCommandDto::Trim {
            clip: clip.id,
            edge: if start {
                ClipEdge::Start
            } else {
                ClipEdge::End
            },
            delta_ticks: if start {
                at - clip.start_ticks
            } else {
                at - clip.start_ticks - clip.duration_ticks
            },
            style: TrimStyle::Ripple,
        })
    }

    fn edits(&self) -> impl Iterator<Item = i64> {
        self.clips()
            .filter(|(track, _)| track.kind != TrackType::Caption)
            .flat_map(|(_, clip)| [clip.start_ticks, clip.start_ticks + clip.duration_ticks])
    }

    pub(crate) fn view(
        &self,
        language: Language,
        assistants: &Assistants,
        keys: &Keys,
    ) -> Element<'_, Message> {
        let panels = pane_grid::PaneGrid::new(&self.panels, |_, panel, _| {
            pane_grid::Content::new(match panel {
                Panel::Media => self.media(language),
                Panel::Monitor => self.program(language),
                Panel::Side => self.side(language, assistants),
                Panel::Timeline => self.timeline_view(language),
            })
        })
        .width(Fill)
        .height(Fill)
        .spacing(8)
        .min_size(170)
        .on_resize(8, Message::PanelResized);
        let mut page = Column::new().spacing(8).padding(8);
        page = page.push(self.bar(language));
        let proposal = self.rhythm.view(language);
        page = page.push(proposal.map(|bar| bar.map(Message::Rhythm)));
        let canvas = self.canvas.as_ref().map(|canvas| canvas.view(language));
        page = page.push(canvas.map(|bar| bar.map(Message::Canvas)));
        let unnesting = self.unnesting.as_ref().map(|asked| asked.view(language));
        page = page.push(unnesting.map(|bar| bar.map(Message::UnnestAnswered)));
        let exchange = self.exchange.view(language);
        page = page.push(exchange.map(|bar| bar.map(Message::Exchange)));
        if let Some(notice) = &self.notice {
            page = page.push(
                container(
                    row![
                        text(notice).size(13).width(Fill),
                        self.duty
                            .is_some_and(|duty| notice.ends_with(duty))
                            .then(|| copy_credits(language)),
                        button(text("✕").size(13))
                            .style(style::quiet)
                            .on_press(Message::NoticeClosed),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .padding([4, 10])
                .style(style::notice),
            );
        }
        let missing = self
            .timeline
            .as_ref()
            .and_then(|timeline| timeline.missing_font.as_ref());
        if let Some(font) = missing {
            page = page.push(brand::missing_font(font, language));
        }
        let asks = self.toolbox.visible().shows("export.rating");
        let question = self.examples.question(self.project.id, language);
        if let Some(question) = question.filter(|_| asks) {
            page = page.push(question.map(Message::Examples));
        }
        let page = page.push(panels).into();
        let Some(timeline) = &self.timeline else {
            return stack![page].into();
        };
        let context = Context {
            timeline,
            selection: &self.selection,
            can_paste: self.clipboard.is_some(),
            has_brand: !self.kit.is_empty(),
            has_source: self.source.is_some(),
            marked: self.montage.range(),
            keys,
            visible: self.toolbox.visible(),
            language,
        };
        match (self.menu, self.toolbox.spot()) {
            (Some(menu), _) => menu.over(page, &context, self.size),
            (None, Some(spot)) => Room {
                actions: context.actions(spot),
                clip: self.inspected.as_ref().map(Inspected::kind),
                language,
                toolbox: &self.toolbox,
            }
            .over(page),
            (None, None) => stack![page].into(),
        }
    }

    fn duration(&self) -> i64 {
        self.timeline
            .as_ref()
            .map_or(0, |timeline| timeline.duration_ticks)
    }

    fn bar(&self, language: Language) -> Element<'_, Message> {
        let ready = self
            .timeline
            .as_ref()
            .is_some_and(|timeline| timeline.duration_ticks > 0);
        let mut bar = row![
            action(language.pick("Proyectos", "Projects"), Some(Message::Leave)),
            text(&self.project.name).size(16),
            Space::new().width(Fill),
        ]
        .spacing(10)
        .align_y(Center);
        for job in &self.jobs {
            let progress = match job.state {
                JobState::Running { progress } => progress,
                _ => 0.0,
            };
            let doing = language.job(job.kind);
            let doing = match (self.outputs.get(&job.id), &job.state) {
                (Some(name), JobState::Queued) => {
                    format!("{name} ({})", language.pick("en cola", "waiting"))
                }
                (Some(name), _) => format!("{doing} {name}"),
                (None, _) => doing.to_owned(),
            };
            bar = bar
                .push(text(doing).size(12))
                .push(container(progress_bar(0.0..=1.0, progress).girth(8)).width(120))
                .push(action("✕", Some(Message::CancelJob(job.id))));
        }
        let bar = bar.push(
            button(text(language.pick("Exportar", "Export")).size(13))
                .style(style::chosen)
                .on_press_maybe(ready.then(|| Message::ShowExport(self.exporting.is_none()))),
        );
        match &self.exporting {
            Some(exporting) => {
                let offers = self.toolbox.visible().shows("export.platform");
                let has_captions = self.timeline.as_deref().is_some_and(captions::has_any);
                let asks = has_captions && self.toolbox.shows("export.subtitles");
                let shows = |id| self.toolbox.visible().shows(id);
                let sections = Sections {
                    format: shows("export.format"),
                    quality: shows("export.quality"),
                    range: shows("export.range"),
                    edit: shows("export.edit"),
                };
                let options = match &exporting.unconfirmed {
                    Some(export) => replace_question(export, language),
                    None => exporting.view(self.duration(), (offers, asks), sections, language),
                };
                let options = container(options).id(focus::DIALOG);
                column![bar, options].spacing(8).into()
            }
            None => column![bar].into(),
        }
    }

    fn media(&self, language: Language) -> Element<'_, Message> {
        let listed = self.captions.is_open;
        let place = |label, web| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(self.web.shown == web && !listed))
                .on_press(Message::Web(web::Event::Shown(web)))
        };
        let offers = listed || self.toolbox.shows("title.caption-list");
        let captions = offers.then(|| {
            button(text(language.pick("Subtítulos", "Captions")).size(12))
                .padding([4, 10])
                .style(style::toggle(listed))
                .on_press(Message::Captions(captions::Message::Shown(true)))
        });
        let places = row![
            place(language.pick("Medios", "Media"), false),
            place(
                language.pick("Buscar en internet", "Search the internet"),
                true
            ),
            captions,
        ]
        .spacing(4)
        .wrap()
        .vertical_spacing(4);
        let places = choices(places);
        let timeline = self.timeline.as_ref().filter(|_| listed);
        let content = if let Some(timeline) = timeline {
            let list = self.captions.view(timeline, self.playhead, language);
            list.map(Message::Captions)
        } else if self.web.shown {
            self.web.view(&self.assets, language).map(Message::Web)
        } else {
            self.own_media(language)
        };
        container(column![places, content].spacing(10).padding(12))
            .width(Fill)
            .height(Fill)
            .style(style::panel)
            .into()
    }

    fn own_media(&self, language: Language) -> Element<'_, Message> {
        let mut list = Column::new().spacing(10);
        for asset in &self.assets {
            let name = self.names.get(&asset.id).map_or("", String::as_str);
            let picture: Element<'_, Message> = match self.thumbnails.get(&(asset.id, 0)) {
                Some(handle) => iced::widget::image(handle.clone()).width(84).into(),
                None => Space::new().width(84).height(48).into(),
            };
            let state = if !asset.available {
                language.pick("No se encuentra el archivo", "The file is missing")
            } else if asset.analyzed {
                language.pick("Analizado", "Analyzed")
            } else {
                language.pick("Sin analizar", "Not analyzed")
            };
            let length = asset.duration_ticks.map_or(String::new(), clock);
            list = list.push(
                row![
                    mouse_area(picture).on_press(Message::SourceOpened(asset.id)),
                    column![
                        text(name).size(12),
                        text(format!("{length}  {state}"))
                            .size(11)
                            .style(if asset.available {
                                style::muted
                            } else {
                                text::danger
                            }),
                        asset.credit.as_ref().map(|credit| {
                            text(web::credit_line(credit)).size(11).style(style::muted)
                        }),
                        row![
                            small(
                                language.pick("Ver", "View"),
                                Message::SourceOpened(asset.id)
                            ),
                            small(
                                language.pick("Insertar", "Insert"),
                                Message::Place(asset.id, PlaceMode::Insert)
                            ),
                            small(
                                language.pick("Sobrescribir", "Overwrite"),
                                Message::Place(asset.id, PlaceMode::Overwrite)
                            ),
                        ]
                        .push(self.offers_sticker(asset).then(|| {
                            small(
                                language.pick("Pegatina", "Sticker"),
                                Message::Sticker(stickers::Event::Placed(asset.id)),
                            )
                        }))
                        .push(asset.has_audio.then(|| {
                            multicam::choose(&self.recordings, &self.assets, asset, language)
                        }))
                        .spacing(4)
                        .wrap()
                        .vertical_spacing(4),
                    ]
                    .spacing(4),
                ]
                .spacing(8),
            );
        }
        if self.assets.is_empty() {
            list = list.push(
                text(language.pick(
                    "Arrastra aquí tus vídeos o pulsa Importar.",
                    "Drop your videos here or press Import.",
                ))
                .size(13)
                .style(style::muted),
            );
        }
        let has_credits = self.assets.iter().any(|asset| asset.credit.is_some());
        column![
            row![
                action(
                    language.pick("Importar", "Import"),
                    Some(Message::ChooseFiles)
                ),
                has_credits.then(|| copy_credits(language)),
            ]
            .spacing(6)
            .align_y(Center),
            multicam::chosen(self.recordings.len(), language),
            scrollable(list).height(Fill),
        ]
        .spacing(10)
        .into()
    }

    fn program(&self, language: Language) -> Element<'_, Message> {
        let source = self.source.as_ref().filter(|_| self.watching_source());
        let total = source.map_or_else(
            || {
                self.timeline
                    .as_ref()
                    .map_or(0, |timeline| timeline.duration_ticks)
            },
            |source| source.duration,
        );
        let jump = |label, transport| small(label, Message::Transport(transport));
        let play = if self.playing {
            language.pick("Pausa", "Pause")
        } else {
            language.pick("Reproducir", "Play")
        };
        let view = |label, active, message: Option<Message>| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(active))
                .on_press_maybe(message)
        };
        let name = source
            .and_then(|source| self.names.get(&source.asset))
            .map_or("", String::as_str);
        let views = row![
            view(
                language.pick("Origen", "Source"),
                source.is_some(),
                self.source.is_some().then_some(Message::ViewChosen(true))
            ),
            view(
                language.pick("Programa", "Program"),
                source.is_none(),
                Some(Message::ViewChosen(false))
            ),
            text(name).size(12).style(style::muted).width(Fill),
        ]
        .spacing(6)
        .align_y(Center);
        let shown = self.timeline.as_ref().filter(|_| source.is_none());
        let views = FormatDto::ALL.into_iter().fold(views, |views, format| {
            let chosen = shown.map(|timeline| (timeline.width, timeline.height) == format.size());
            let is_shown = self.toolbox.shows("timeline.format");
            views.extend(is_shown.then(|| {
                view(
                    format.name(),
                    chosen == Some(true),
                    (chosen == Some(false))
                        .then_some(Message::Edit(TimelineCommandDto::SetFormat { format })),
                )
                .into()
            }))
        });
        let transport = row![
            text(clock(self.position())).size(13).width(80),
            Space::new().width(Fill),
            jump("|<", Transport::Start),
            jump("<", Transport::PreviousFrame),
            button(text(play).size(12))
                .style(style::chosen)
                .on_press(Message::Transport(Transport::PlayPause)),
            jump(">", Transport::NextFrame),
            jump(">|", Transport::End),
            Space::new().width(Fill),
            text(clock(total)).size(13).style(style::muted).width(80),
        ]
        .spacing(6)
        .align_y(Center);
        let picture = shader(Monitor(Arc::clone(&self.surface)))
            .width(Fill)
            .height(Fill);
        let target = shown.filter(|_| self.coloring.picking.is_some());
        let target = target.map(|timeline| {
            let size = (timeline.width, timeline.height);
            coloring_panel::eyedropper(size, self.coloring.aim)
        });
        let mut content = column![
            views,
            self.coloring.divider(language),
            stack![picture].extend(target),
        ]
        .spacing(8)
        .padding(8);
        if let Some(source) = source {
            content = content.push(source.controls(language));
        } else if let Some(timeline) = shown {
            content = content.push(multicam::panel(
                timeline,
                self.playhead,
                &self.names,
                &self.thumbnails,
                language,
            ));
        }
        container(content.push(transport))
            .width(Fill)
            .height(Fill)
            .style(style::panel)
            .into()
    }

    fn side(&self, language: Language, assistants: &Assistants) -> Element<'_, Message> {
        let content = if let Some(panel) = self.montage.panel {
            let timeline = self.timeline.as_deref();
            let shown = self
                .montage
                .view(panel, timeline, self.selection.len(), language);
            shown.map(Message::Montage)
        } else if let Some(inspected) = &self.inspected {
            inspected.view(language, self.playhead, self.scopes.as_ref(), &self.montage)
        } else {
            let clips = self.colored().len();
            let has = |option: &str| self.toolbox.shows(option);
            let colors = (clips > 1).then(|| self.coloring.together(clips, &has, language));
            Column::new()
                .push(colors.flatten())
                .push(self.assistant(language, assistants))
                .into()
        };
        container(content)
            .width(Fill)
            .height(Fill)
            .style(style::panel)
            .into()
    }

    fn assistant(&self, language: Language, assistants: &Assistants) -> Element<'_, Message> {
        if let Some(outbound) = &self.outbound {
            return consent(outbound, language);
        }
        let ready = !self.brief.trim().is_empty() && self.assets.iter().any(|asset| asset.analyzed);
        let limit = |label, value: u32, message: fn(u32) -> Message| {
            row![
                text(label).size(12).width(60),
                slider(5..=120, value, message),
                text(format!("{value} s")).size(12).width(44),
            ]
            .spacing(8)
            .align_y(Center)
        };
        let mut content = column![
            heading(language.pick("Generar con IA", "Generate with AI")),
            text_input(
                language.pick("¿Qué vídeo quieres?", "What video do you want?"),
                &self.brief
            )
            .on_input(Message::BriefTyped)
            .on_submit_maybe(ready.then_some(Message::Generate))
            .size(14),
            self.microphone(Prompt::Brief, language),
            limit(
                language.pick("Mínimo", "Minimum"),
                self.limits.0,
                Message::MinimumChosen
            ),
            limit(
                language.pick("Máximo", "Maximum"),
                self.limits.1,
                Message::MaximumChosen
            ),
            self.examples.picker(language).map(Message::Examples),
            action(
                language.pick("Generar borrador", "Generate draft"),
                ready.then_some(Message::Generate)
            ),
        ]
        .spacing(10)
        .push(engine(assistants.summary(Job::Drafts, language), language));
        if self.clips().next().is_some() {
            let ready = !self.request.trim().is_empty();
            content = content
                .push(heading(
                    language.pick("Pedir un cambio", "Ask for a change"),
                ))
                .push(
                    text_input(
                        language.pick("Más corto, otro título…", "Shorter, another title…"),
                        &self.request,
                    )
                    .on_input(Message::RequestTyped)
                    .on_submit_maybe(ready.then_some(Message::Refine))
                    .size(14),
                )
                .push(
                    self.montage
                        .limits(language, |id| self.toolbox.shows(id))
                        .map(Message::Montage),
                )
                .push(self.microphone(Prompt::Request, language))
                .push(engine(assistants.summary(Job::Changes, language), language));
        }
        let replies = self
            .replies
            .iter()
            .rev()
            .fold(Column::new().spacing(8), |list, reply| {
                list.push(text(reply).size(12).style(style::muted))
            });
        if !self.replies.is_empty() {
            content = content.push(container(scrollable(replies).width(Fill)).max_height(140));
        }
        let timeline = self.timeline.as_deref();
        let is_used = timeline.is_some_and(|timeline| {
            timeline.has_brand_clips || timeline.is_branded && !self.kit.is_empty()
        });
        if is_used || self.toolbox.shows("timeline.brand") {
            content = content.push(brand::switch(&self.kit, timeline, language));
        }
        let voice = self.voice.view(!self.brief.trim().is_empty(), language);
        content = content.push(voice.map(Message::Voice));
        if self.posts.has_any() || self.toolbox.visible().shows("export.post") {
            let posts = self.posts.view(self.clips().next().is_some(), language);
            content = content
                .push(posts.map(Message::Posts))
                .push(engine(assistants.summary(Job::Posts, language), language));
        }
        scrollable(content.padding(12)).height(Fill).into()
    }

    fn scene<'a>(&'a self, timeline: &'a TimelineDto, language: Language) -> Scene<'a> {
        Scene {
            timeline,
            language,
            names: &self.names,
            waveforms: &self.waveforms,
            thumbnails: &self.thumbnails,
            beats: &self.rhythm.beats,
            selection: &self.selection,
            playhead: self.playhead,
            zoom: self.zoom,
            scroll: self.scroll,
            tool: self.tool,
            snapping: self.snapping,
            marks: (self.montage.start, self.montage.end),
            cache: &self.cache,
            meters: self.toolbox.shows("track.meters").then_some(&self.meters),
        }
    }

    fn zoom_slider(&self) -> Element<'_, Message> {
        let zoom = self.zoom.max(1.0).ln();
        slider(0.0..=7.0, zoom, |value: f32| {
            Message::ZoomChosen(value.exp())
        })
        .step(0.05_f32)
        .width(160)
        .into()
    }

    fn montage_tools(&self, language: Language) -> Element<'_, Message> {
        let bar = self.montage.bar(language, |id| self.toolbox.shows(id));
        bar.map(Message::Montage)
    }

    fn total_meter(&self, language: Language) -> Option<Element<'_, Message>> {
        let is_shown = self.toolbox.shows("track.meters");
        is_shown.then(|| self.meters.master(language))
    }

    fn toolbar(&self, language: Language) -> Element<'_, Message> {
        let undo = self
            .timeline
            .as_ref()
            .is_some_and(|timeline| timeline.can_undo);
        let redo = self
            .timeline
            .as_ref()
            .is_some_and(|timeline| timeline.can_redo);
        let toggle = |label, active, message| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(active))
                .on_press(message)
        };
        let blade = self.tool == Tool::Blade;
        let tools = [
            (
                "edit.select-tool",
                toggle(
                    language.pick("Selección (V)", "Select (V)"),
                    self.tool == Tool::Select,
                    Message::ToolChosen(Tool::Select),
                )
                .into(),
            ),
            (
                "edit.blade",
                toggle(
                    language.pick("Cuchilla (B)", "Blade (B)"),
                    blade,
                    Message::ToolChosen(Tool::Blade),
                )
                .into(),
            ),
            (
                "edit.snap",
                toggle(
                    language.pick("Imán (S)", "Snap (S)"),
                    self.snapping,
                    Message::SnappingToggled,
                )
                .into(),
            ),
            (
                "edit.undo",
                action(
                    language.pick("Deshacer", "Undo"),
                    undo.then_some(Message::Shortcut(Shortcut::Undo)),
                ),
            ),
            (
                "edit.redo",
                action(
                    language.pick("Rehacer", "Redo"),
                    redo.then_some(Message::Shortcut(Shortcut::Redo)),
                ),
            ),
            (
                "title.add",
                action(language.pick("Título", "Title"), Some(Message::AddTitle)),
            ),
            (
                "title.captions",
                action(
                    language.pick("Crear subtítulos", "Create captions"),
                    Some(Message::Edit(TimelineCommandDto::CreateCaptions)),
                ),
            ),
            (
                "track.add-video",
                action(
                    language.pick("+ Pista vídeo", "+ Video track"),
                    Some(Message::AddTrack(TrackType::Video)),
                ),
            ),
            (
                "track.add-audio",
                action(
                    language.pick("+ Pista audio", "+ Audio track"),
                    Some(Message::AddTrack(TrackType::Audio)),
                ),
            ),
        ];
        let shown = tools
            .into_iter()
            .filter(|(option, _)| {
                let is_active = blade && matches!(*option, "edit.blade" | "edit.select-tool");
                is_active || self.toolbox.shows(option)
            })
            .map(|(_, tool)| tool);
        Row::with_children(shown)
            .push(self.montage_tools(language))
            .push(toolbox::more(self.spot(), language))
            .push(Space::new().width(Fill))
            .extend(self.total_meter(language))
            .push(self.zoom_slider())
            .spacing(6)
            .align_y(Center)
            .into()
    }

    fn timeline_view(&self, language: Language) -> Element<'_, Message> {
        let tools = self.toolbar(language);
        let body: Element<'_, Message> = match &self.timeline {
            Some(timeline) => responsive(move |room| {
                let scene = self.scene(timeline, language);
                let height = content_height(timeline).max(room.height);
                let canvas = canvas::Canvas::new(scene).width(Fill).height(height);
                let lanes = lanes::with_switches(canvas, timeline);
                let lanes = scrollable(lanes.map(Message::Gesture))
                    .id(lanes::SCROLL)
                    .on_scroll(|viewport| Message::TimelineScrolled(viewport.absolute_offset().y))
                    .height(Fill);
                control(lanes)
                    .menu(Message::MenuAsked)
                    .menu_everywhere()
                    .into()
            })
            .into(),
            None => Space::new().height(Fill).into(),
        };
        container(
            column![tools, self.nested.bar(language), body]
                .spacing(8)
                .padding(8),
        )
        .width(Fill)
        .height(Fill)
        .style(style::panel)
        .into()
    }
}

fn crosses(clip: &ClipDto, at: i64) -> bool {
    clip.start_ticks < at && at < clip.start_ticks + clip.duration_ticks
}

fn consent(outbound: &str, language: Language) -> Element<'_, Message> {
    column![
        heading(language.pick("Antes de enviar", "Before sending")),
        text(language.pick(
            "Este texto saldrá de tu equipo hacia la IA en la nube. No se envían vídeos, imágenes ni sonido. El permiso vale también para los siguientes envíos.",
            "This text will leave your computer for the cloud assistant. No video, picture or sound is sent. The permission also covers what you send later.",
        ))
        .size(13),
        text(language.pick(
            "Además van las instrucciones fijas del editor, sin datos tuyos. Mientras trabaja, la IA recibe el resultado de sus cambios: textos, tiempos y nombres de archivos, pistas, estilos, efectos e imágenes guardados. Tras un borrador se repiten tu petición y tu perfil para elegir las opciones de la pantalla. Claude Code y Codex pueden añadir datos técnicos, como el sistema y la carpeta temporal.",
            "The fixed instructions of the editor go too, without your data. While it works, the assistant receives the result of its changes: texts, times and names of files, tracks, and saved looks, effects and stills. After a draft, your request and profile are sent again to choose the options on screen. Claude Code and Codex may add technical data, such as the system and the temporary folder.",
        ))
        .size(11)
        .style(style::muted),
        scrollable(text(outbound).size(11).style(style::muted)).height(Fill),
        row![
            action(
                language.pick("Cancelar", "Cancel"),
                Some(Message::ConsentAnswered(false))
            ),
            button(text(language.pick("Permitir y continuar", "Allow and continue")).size(13))
                .style(style::chosen)
                .on_press(Message::ConsentAnswered(true)),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .padding(12)
    .into()
}

fn engine<'a>(summary: String, language: Language) -> Element<'a, Message> {
    row![
        text(summary).size(11).style(style::muted).width(Fill),
        button(text(language.pick("Cambiar IA", "Change AI")).size(11))
            .padding([2, 8])
            .style(style::quiet)
            .on_press(Message::ChooseAssistants),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

fn action(label: &str, message: Option<Message>) -> Element<'_, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::quiet)
        .on_press_maybe(message)
        .into()
}

fn small(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(11))
        .padding([3, 7])
        .style(style::quiet)
        .on_press(message)
        .into()
}

fn copy_credits<'a>(language: Language) -> Element<'a, Message> {
    small(
        language.pick("Copiar créditos", "Copy credits"),
        Message::Web(web::Event::CopyCredits),
    )
}

fn file_name(path: &str) -> String {
    let path = path.replace('\\', "/");
    Path::new(&path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

async fn choose_files() -> Vec<PathBuf> {
    let files = rfd::AsyncFileDialog::new()
        .add_filter(
            "Media",
            &[
                "mp4", "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "m4a", "aac", "flac",
                "png", "jpg", "jpeg", "webp",
            ],
        )
        .pick_files()
        .await;
    files
        .unwrap_or_default()
        .iter()
        .map(|file| file.path().to_owned())
        .collect()
}

async fn choose_lut() -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new().add_filter("LUT", &["cube"]);
    dialog.pick_file().await.map(|file| file.path().to_owned())
}

async fn choose_output(name: String, extension: &'static str) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new().set_file_name(name);
    if !extension.is_empty() {
        dialog = dialog.add_filter(extension.to_uppercase(), &[extension]);
    }
    dialog.save_file().await.map(|file| file.path().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_sizes_are_restored_and_unusable_ones_are_ignored() {
        let shown = |saved: &[f32]| {
            let mut found = Vec::new();
            ratios(panels(saved).layout(), &mut found);
            found
        };
        assert_eq!(shown(&[]), PANEL_RATIOS);
        assert_eq!(shown(&[0.5, 0.3, 0.6]), [0.5, 0.3, 0.6]);
        assert_eq!(shown(&[0.0, 0.3]), [0.65, 0.3, 0.75]);
    }
}
