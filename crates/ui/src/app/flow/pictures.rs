use super::*;
use crate::menu::Choice;
use crate::timeline::{Gesture, Spot};
use contracts::{
    AiConnectionDto, AiModelDto, AiSettingsDto, AssetDto, CaptionLook, ClipDto, ClipKind, JobId,
    JobKind, JobState, JobStatusDto, PickedByDto, ServiceError, StartSetDto, TICKS_PER_SECOND,
    ThumbnailDto, TimelineDto, ToolViewDto, TrackDto, TrackType,
};
use iced::Point;
use iced::wgpu;
use std::fs::{self, File};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

const SECOND: i64 = TICKS_PER_SECOND;
const SIZES: [Size; 3] = [
    Size::new(1280.0, 720.0),
    Size::new(1440.0, 900.0),
    Size::new(1920.0, 1080.0),
];
const SHOTS: [(&str, u8, i64); 5] = [
    ("Entrada al taller.mp4", 0, 3),
    ("Plano del producto.mp4", 1, 4),
    ("Manos montando.mp4", 2, 3),
    ("Resultado final.mp4", 3, 5),
    ("Exterior.mp4", 4, 3),
];

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "a small drawn landscape needs no exact numbers"
)]
fn landscape(width: u32, height: u32, tone: u8) -> Vec<u8> {
    let tones = [
        ([238, 196, 150], [96, 92, 120]),
        ([168, 204, 214], [44, 84, 98]),
        ([232, 214, 168], [116, 84, 62]),
        ([206, 188, 220], [72, 66, 112]),
        ([184, 214, 180], [48, 88, 72]),
    ];
    let (sky, ground) = tones[usize::from(tone) % tones.len()];
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (across, down) = (x as f32 / width as f32, y as f32 / height as f32);
            let ridge = |level: f32, wave: f32| {
                level + 0.05 * (across * wave + f32::from(tone)).sin() - 0.03 * (across * 9.0).cos()
            };
            let sun = (across - 0.68).hypot((down - 0.3) * height as f32 / width as f32) < 0.13;
            let depth = if down > ridge(0.78, 5.0) {
                1.0
            } else if down > ridge(0.62, 7.0) {
                0.72
            } else if down > ridge(0.5, 4.0) {
                0.45
            } else if sun {
                -0.6
            } else {
                down * 0.35
            };
            let mixed = |from: u8, to: u8| {
                let (from, to) = (f32::from(from), f32::from(to));
                (from + (to - from) * depth).clamp(0.0, 255.0) as u8
            };
            pixels.extend([
                mixed(sky[0], ground[0]),
                mixed(sky[1], ground[1]),
                mixed(sky[2], ground[2]),
                255,
            ]);
        }
    }
    pixels
}

#[derive(Default)]
struct Painted {
    picture: Mutex<Option<wgpu::TextureView>>,
    is_lit: AtomicBool,
}

impl VideoSurface for Painted {
    fn attach(&self, gpu: GpuHandle) {
        let size = wgpu::Extent3d {
            width: 540,
            height: 960,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width * 4),
            rows_per_image: None,
        };
        let pixels = landscape(size.width, size.height, 1);
        gpu.queue
            .write_texture(texture.as_image_copy(), &pixels, layout, size);
        *self.picture.lock().unwrap() =
            Some(texture.create_view(&wgpu::TextureViewDescriptor::default()));
    }

    fn latest_frame(&self) -> Option<SurfaceFrame> {
        let is_lit = self.is_lit.load(Ordering::Relaxed);
        let view = self.picture.lock().unwrap().clone().filter(|_| is_lit)?;
        Some(SurfaceFrame {
            view,
            size: (1080, 1920),
            sequence: 1,
        })
    }

    fn watch_colors(&self, _: bool) {}

    fn latest_sample(&self) -> Option<Arc<SurfaceSample>> {
        None
    }
}

fn assets() -> Vec<AssetDto> {
    let video = SHOTS.map(|(name, _, seconds)| (name, seconds * 4, true));
    let sound = [
        ("Voz en off.wav", 18, false),
        ("Fondo tranquilo.mp3", 95, false),
    ];
    let all = video.into_iter().chain(sound);
    all.map(|(name, seconds, has_video)| AssetDto {
        id: Uuid::now_v7(),
        path: name.into(),
        duration_ticks: Some(seconds * SECOND),
        width: 1080,
        height: 1920,
        has_video,
        has_audio: true,
        analyzed: true,
        available: true,
        credit: None,
    })
    .collect()
}

fn draft(empty: &TimelineDto, assets: &[AssetDto]) -> TimelineDto {
    let (track, clip) = (&empty.tracks[0], &empty.tracks[0].clips[0]);
    let placed = |kind, start: i64, length: i64| ClipDto {
        id: Uuid::now_v7(),
        start_ticks: start,
        duration_ticks: length,
        kind,
        ..clip.clone()
    };
    let lane = |name: &str, kind, clips| TrackDto {
        id: Uuid::now_v7(),
        name: name.into(),
        kind,
        clips,
        ..track.clone()
    };
    let asset = |index: usize| ClipKind::Asset {
        asset_id: assets[index].id,
        source_start_ticks: 0,
    };
    let title = |text: &str| ClipKind::Title { text: text.into() };
    let mut at = 0;
    let shots = SHOTS.iter().enumerate().map(|(index, (_, _, seconds))| {
        let clip = placed(asset(index), at, seconds * SECOND);
        at += seconds * SECOND;
        clip
    });
    let shots = shots.collect();
    let lines = [
        "¿Tu mesa cojea?",
        "Mira cómo lo arreglamos",
        "en menos de diez minutos",
        "sin herramientas raras",
        "y queda como nueva.",
        "Pide la tuya hoy.",
    ];
    let captions = lines.iter().zip(0..).map(|(line, index)| {
        let kind = ClipKind::Caption {
            text: (*line).into(),
            style: CaptionLook::Block,
        };
        placed(kind, index * 3 * SECOND, 5 * SECOND / 2)
    });
    let titles = vec![
        placed(title("Arréglalo tú"), 0, 5 * SECOND / 2),
        placed(title("Pide la tuya"), 15 * SECOND, 3 * SECOND),
    ];
    TimelineDto {
        duration_ticks: 18 * SECOND,
        can_undo: true,
        tracks: vec![
            lane("V1", TrackType::Video, shots),
            lane("V2", TrackType::Video, titles),
            lane("C1", TrackType::Caption, captions.collect()),
            lane(
                "A1",
                TrackType::Audio,
                vec![placed(asset(5), 0, 18 * SECOND)],
            ),
            lane(
                "A2",
                TrackType::Audio,
                vec![placed(asset(6), 0, 18 * SECOND)],
            ),
        ],
        ..empty.clone()
    }
}

struct Painter {
    person: Person,
    monitor: Arc<Painted>,
    shots: Vec<Uuid>,
    captions: Vec<Uuid>,
    job: JobId,
    folder: PathBuf,
    suffix: String,
}

impl Painter {
    fn new(folder: PathBuf, size: Size, theme: ThemeDto) -> Self {
        let mut person = Person::new();
        let monitor = Arc::new(Painted::default());
        person.app.surface = Arc::clone(&monitor) as Arc<dyn VideoSurface>;
        person.screen = Screen::new(size);
        person.tell(Message::Resized(size));
        if theme == ThemeDto::Light {
            person.tell(Message::ThemeChanged);
        }
        let basic = ToolViewDto::of(StartSetDto::Basic, PickedByDto::Start);
        person.services.studio.tools.lock().unwrap().view = basic;
        let name = if theme == ThemeDto::Light {
            "light"
        } else {
            "dark"
        };
        Self {
            person,
            monitor,
            shots: Vec::new(),
            captions: Vec::new(),
            job: JobId(Uuid::now_v7()),
            folder,
            suffix: format!("{name}-{}x{}", size.width, size.height),
        }
    }

    fn editor(&mut self, message: editor::Message) {
        self.person.tell(Message::Editor(message));
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "windows are whole and positive"
    )]
    fn write(&mut self, name: &str, is_setup: bool) {
        self.person.look();
        let before = self.person.app.setup.current();
        let form = Form::new(
            Arc::new(Settings(Mutex::new(SetupDto {
                speech_model: None,
                ..before
            }))),
            true,
        );
        let theme = style::theme(self.person.app.setup.current().theme);
        let view = if is_setup {
            container(form.view().map(Message::Setup))
                .padding(24)
                .into()
        } else {
            self.person.app.view()
        };
        let size = self.person.app.size;
        let size = Size::new(size.width as u32, size.height as u32);
        let pixels = self.person.screen.picture(view, &theme, size);
        let path = self.folder.join(format!("{name}-{}.ppm", self.suffix));
        let mut file = File::create(path).unwrap();
        writeln!(file, "P6\n{} {}\n255", size.width, size.height).unwrap();
        let colors: Vec<u8> = pixels
            .chunks(4)
            .flat_map(|pixel| &pixel[..3])
            .copied()
            .collect();
        file.write_all(&colors).unwrap();
    }

    fn save(&mut self, name: &str) {
        self.write(name, false);
    }

    fn connect(&mut self) {
        let model = Some(AiModelDto {
            connection: AiConnectionDto::ClaudePlan,
            model: "demo".into(),
        });
        self.person
            .tell(Message::Assistants(assistants::Message::Loaded(Ok(
                AiSettingsDto {
                    drafts: model.clone(),
                    changes: model.clone(),
                    posts: model,
                },
            ))));
    }

    fn open(&mut self) {
        self.person.tell(Message::Created(Ok(ProjectSummary {
            id: self.person.services.project,
            name: "Mesa renovada".into(),
        })));
        let blank = block_on(self.person.services.snapshot(self.person.services.project)).unwrap();
        let blank = TimelineDto {
            tracks: vec![TrackDto {
                clips: Vec::new(),
                ..blank.tracks[0].clone()
            }],
            duration_ticks: 0,
            ..(*blank).clone()
        };
        self.editor(editor::Message::Loaded(Ok(Arc::new(blank))));
    }

    fn fill(&mut self, assets: &[AssetDto]) {
        self.editor(editor::Message::AssetsLoaded(Ok(assets.to_vec())));
        for (asset, (_, tone, _)) in assets.iter().zip(SHOTS) {
            let picture = ThumbnailDto {
                width: 160,
                height: 90,
                rgba: landscape(160, 90, tone),
            };
            self.editor(editor::Message::Thumbnail(asset.id, 0, Ok(picture)));
        }
        for asset in assets {
            let peaks =
                (0..5000_u32).map(|at| ((at * at / 7) % 90) as u8 + (at / 40 % 2) as u8 * 90);
            self.editor(editor::Message::Waveform(asset.id, Ok(peaks.collect())));
        }
    }

    fn run(&mut self, kind: JobKind, progress: f32) {
        self.report(kind, JobState::Running { progress });
    }

    fn report(&mut self, kind: JobKind, state: JobState) {
        let id = self.job;
        self.editor(editor::Message::JobChanged(JobStatusDto {
            id,
            kind,
            state,
        }));
    }

    fn home(&mut self) {
        self.write("00-setup", true);
        self.person.tell(Message::Projects(Ok(Vec::new())));
        self.person.tell(Message::TabChosen(Tab::Assistants));
        self.save("01-first-run");
        let names = [
            "Mesa renovada",
            "Oferta de primavera",
            "Taller por dentro",
            "Tres consejos",
        ];
        let projects = names.map(|name| ProjectSummary {
            id: Uuid::now_v7(),
            name: name.into(),
        });
        self.person.tell(Message::Projects(Ok(projects.into())));
        for (tab, name) in [
            (Tab::Profile, "02-home"),
            (Tab::Examples, "03-examples"),
            (Tab::Brand, "04-brand"),
            (Tab::Setup, "05-settings"),
        ] {
            self.person.tell(Message::TabChosen(tab));
            self.save(name);
        }
        self.connect();
        self.person.tell(Message::TabChosen(Tab::Assistants));
        self.save("06-ai-settings");
        self.person.tell(Message::NameTyped("Mesa renovada".into()));
        self.save("07-new-project");
        self.person.tell(Message::NameTyped(String::new()));
    }

    fn making(&mut self) {
        self.open();
        self.save("08-editor-empty");
        let assets = assets();
        self.fill(&assets);
        let brief = "Un vídeo corto que enseñe cómo arreglamos una mesa y anime a pedirla";
        self.editor(editor::Message::BriefTyped(brief.into()));
        self.save("09-brief");
        self.run(JobKind::Draft, 0.45);
        self.save("10-generating");
        self.report(JobKind::Draft, JobState::Cancelled);
        let blank = block_on(self.person.services.snapshot(self.person.services.project)).unwrap();
        let draft = draft(&blank, &assets);
        let ids = |index: usize| {
            draft.tracks[index]
                .clips
                .iter()
                .map(|clip| clip.id)
                .collect()
        };
        (self.shots, self.captions) = (ids(0), ids(2));
        self.monitor.is_lit.store(true, Ordering::Relaxed);
        self.person.services.show(draft);
        let summary =
            "He montado 5 planos en 18 s con dos títulos, subtítulos y la música bajo la voz.";
        let outcome = contracts::JobOutcome::TimelineEdited {
            revision: 2,
            summary: summary.into(),
        };
        self.report(JobKind::Draft, JobState::Succeeded { outcome });
        self.editor(editor::Message::ZoomChosen(46.0));
        self.editor(editor::Message::Gesture(Gesture::Scrub(4 * SECOND)));
        self.save("11-draft");
    }

    fn changing(&mut self) {
        let clip = self.shots[1];
        self.editor(editor::Message::RequestTyped(
            "Haz el principio más corto".into(),
        ));
        self.save("12-ask-change");
        self.run(JobKind::Refinement, 0.3);
        self.save("13-changing");
        self.report(JobKind::Refinement, JobState::Cancelled);
        self.editor(editor::Message::Gesture(Gesture::Choose(vec![clip])));
        self.save("14-clip-selected");
        let spot = Spot::Clip {
            clip,
            at: 4 * SECOND,
        };
        let height = self.person.app.size.height;
        let place = Point::new(420.0, height - 150.0);
        self.editor(editor::Message::Gesture(Gesture::Menu(spot, place)));
        self.save("15-clip-menu");
        self.editor(editor::Message::Chosen(Choice::More(spot)));
        self.save("16-more-options");
        self.editor(editor::Message::Tools(crate::toolbox::Message::Closed));
        let caption = self.captions[1];
        self.editor(editor::Message::Gesture(Gesture::Choose(vec![caption])));
        self.save("17-caption-selected");
        self.editor(editor::Message::Gesture(Gesture::Choose(Vec::new())));
        self.editor(editor::Message::ShowExport(true));
        self.save("18-export");
        self.editor(editor::Message::ShowExport(false));
        let paths = vec!["Vídeos/Mesa renovada.mp4".into()];
        let outcome = contracts::JobOutcome::Exported { paths };
        self.report(JobKind::Export, JobState::Succeeded { outcome });
        self.save("19-exported");
    }

    fn failing(&mut self) {
        self.editor(editor::Message::JobStarted(Err(ServiceError::AssistantOff)));
        self.save("20-error-no-ai");
        let offline = ServiceError::Unavailable {
            service: "claude".into(),
            retry_after_ms: None,
        };
        self.editor(editor::Message::JobStarted(Err(offline)));
        self.save("21-error-offline");
        self.editor(editor::Message::NoticeClosed);
        let all = crate::toolbox::Message::SetChosen(StartSetDto::All);
        self.editor(editor::Message::Tools(all));
        self.editor(editor::Message::Gesture(Gesture::Choose(vec![
            self.shots[1],
        ])));
        self.save("22-everything");
        self.person
            .tell(Message::Editor(editor::Message::ChooseAssistants));
        self.save("23-ai-window");
    }
}

#[test]
#[ignore = "writes pictures of every screen into the folder named by UI_PICTURES"]
fn every_screen_is_painted() {
    let folder = PathBuf::from(std::env::var("UI_PICTURES").unwrap());
    fs::create_dir_all(&folder).unwrap();
    for size in SIZES {
        for theme in [ThemeDto::Dark, ThemeDto::Light] {
            let mut painter = Painter::new(folder.clone(), size, theme);
            painter.home();
            painter.making();
            painter.changing();
            painter.failing();
        }
    }
}
