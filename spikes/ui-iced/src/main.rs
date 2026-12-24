mod audio;
mod clock;
mod decode;
mod metrics;
mod surface;
mod timeline;
mod title;
mod viewport;

use clock::{AudioShared, now_ns};
use decode::Seek;
use iced::widget::{canvas, column, row, shader, text, text_input};
use iced::{Element, Fill, Size, Subscription, Task, window};
use metrics::Metrics;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Sender, channel, sync_channel};
use std::time::Instant;
use surface::VideoSurface;
use timeline::{Timeline, TimelineView};
use viewport::VideoViewport;

const WARMUP_SECONDS: f64 = 2.0;

#[derive(Clone)]
struct Options {
    video: Option<PathBuf>,
    clips: usize,
    seconds: f64,
    scroll: bool,
    drag: bool,
    layers: Vec<PathBuf>,
    disturb: bool,
    seek_storm: usize,
    screenshot: Option<PathBuf>,
    report: Option<PathBuf>,
}

impl Options {
    fn parse() -> Self {
        let arguments: Vec<String> = std::env::args().collect();
        let value = |name: &str| {
            arguments
                .iter()
                .position(|argument| argument == name)
                .and_then(|index| arguments.get(index + 1))
                .cloned()
        };
        let flag = |name: &str| arguments.iter().any(|argument| argument == name);
        Self {
            video: value("--video").map(PathBuf::from),
            clips: value("--clips").and_then(|v| v.parse().ok()).unwrap_or(500),
            seconds: value("--seconds")
                .and_then(|v| v.parse().ok())
                .unwrap_or(20.0),
            scroll: flag("--scroll"),
            drag: flag("--drag"),
            layers: value("--layers")
                .map(|list| list.split(',').map(PathBuf::from).collect())
                .unwrap_or_default(),
            disturb: flag("--disturb"),
            seek_storm: value("--seek-storm")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            screenshot: value("--screenshot").map(PathBuf::from),
            report: value("--report").map(PathBuf::from),
        }
    }
}

#[derive(Clone, Debug)]
enum Message {
    Frame(Instant),
    Opened(window::Id),
    Typed(String),
    Captured(window::Screenshot),
}

struct App {
    options: Options,
    started: Instant,
    previous: Option<Instant>,
    recording: bool,
    finished: bool,
    captured: bool,
    window: Option<window::Id>,
    next_step: usize,
    typed: String,
    timeline: Timeline,
    surface: Arc<VideoSurface>,
    seeks: Sender<Seek>,
}

impl App {
    fn new(options: Options) -> Self {
        let metrics = Arc::new(Metrics::default());
        let shared = Arc::new(AudioShared::new());
        let surface = Arc::new(VideoSurface::new(Arc::clone(&shared), Arc::clone(&metrics)));
        let (seeks, seek_requests) = channel();
        if let Some(path) = options.video.clone() {
            let (frames, decoded) = sync_channel(8);
            std::thread::spawn(move || {
                if let Err(error) = decode::run(path, shared, frames, seek_requests) {
                    eprintln!("decode: {error:#}");
                }
            });
            let composing = Arc::clone(&surface);
            let extras = options
                .layers
                .iter()
                .cloned()
                .map(|layer| {
                    let (sender, receiver) = sync_channel(8);
                    std::thread::spawn(move || {
                        if let Err(error) = decode::run_silent(layer, sender) {
                            eprintln!("layer: {error:#}");
                        }
                    });
                    receiver
                })
                .collect();
            std::thread::spawn(move || composing.compose_forever(&decoded, extras));
        }
        Self {
            timeline: Timeline::new(options.clips, metrics),
            options,
            started: Instant::now(),
            previous: None,
            recording: false,
            finished: false,
            captured: false,
            window: None,
            next_step: 0,
            typed: String::new(),
            surface,
            seeks,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Opened(id) => self.window = Some(id),
            Message::Typed(value) => self.typed = value,
            Message::Captured(shot) => {
                if let Some(path) = &self.options.screenshot
                    && let Err(error) = save(path, &shot)
                {
                    eprintln!("screenshot: {error:#}");
                }
            }
            Message::Frame(at) => return self.frame(at),
        }
        Task::none()
    }

    fn frame(&mut self, at: Instant) -> Task<Message> {
        let elapsed = at.duration_since(self.started).as_secs_f64();
        if let Some(previous) = self.previous.replace(at) {
            let interval = at.duration_since(previous);
            if interval.as_millis() < 100 {
                let refresh = &self.surface.refresh_ns;
                let smoothed = refresh.load(Ordering::Relaxed);
                let measured = i64::try_from(interval.as_nanos()).unwrap_or(smoothed);
                refresh.store(smoothed + (measured - smoothed) / 20, Ordering::Relaxed);
            }
            self.surface
                .metrics
                .frame_interval(interval.as_secs_f64() * 1000.0);
        }
        if !self.recording && elapsed > WARMUP_SECONDS {
            self.recording = true;
            self.surface.metrics.start();
        }
        if let Some(media) = self.surface.audio.media_time_at(now_ns()) {
            self.timeline.playhead = media as f32 / 1e9;
        }
        if self.options.scroll {
            self.animate(elapsed);
        }
        if self.options.drag {
            let middle = self.options.clips / 2;
            let around = self.timeline.total_seconds / 2.0;
            let wanted = around + 8.0 * (elapsed * 1.3).sin() as f32;
            self.timeline.scroll_seconds = (around - 12.0).max(0.0);
            self.timeline.pixels_per_second = 50.0;
            self.timeline.drag(middle, wanted);
            self.timeline.moved();
        }
        if elapsed > WARMUP_SECONDS + self.options.seconds && !self.finished {
            self.finished = true;
            self.write_report();
            return iced::exit();
        }
        if self.options.screenshot.is_some()
            && !self.captured
            && elapsed > 3.5
            && let Some(id) = self.window
        {
            self.captured = true;
            return window::screenshot(id).map(Message::Captured);
        }
        let due = (elapsed - WARMUP_SECONDS) * 5.0;
        if self.next_step < self.options.seek_storm && due > self.next_step as f64 {
            self.seek(((self.next_step * 17) % 70) as i64 * 1_000_000_000);
            self.next_step += 1;
        }
        if self.options.disturb {
            return self.disturb(elapsed - WARMUP_SECONDS);
        }
        Task::none()
    }

    fn animate(&mut self, elapsed: f64) {
        let zoom = (elapsed * 0.6).sin() * 0.5 + 0.5;
        let all_visible = 1200.0 / f64::from(self.timeline.total_seconds);
        self.timeline.pixels_per_second = (all_visible * (90.0 / all_visible).powf(zoom)) as f32;
        let visible = 1200.0 / self.timeline.pixels_per_second;
        let room = (self.timeline.total_seconds - visible).max(0.0);
        self.timeline.scroll_seconds = room * ((elapsed * 0.35).sin() * 0.5 + 0.5) as f32;
        self.timeline.moved();
    }

    fn disturb(&mut self, elapsed: f64) -> Task<Message> {
        let Some(id) = self.window else {
            return Task::none();
        };
        let step = self.next_step;
        if elapsed < step as f64 {
            return Task::none();
        }
        self.next_step += 1;
        match step {
            0..20 => {
                self.seek(((step * 17) % 55) as i64 * 1_000_000_000);
                Task::none()
            }
            20 => window::resize(id, Size::new(900.0, 600.0)),
            21 => window::resize(id, Size::new(1600.0, 950.0)),
            22 => window::maximize(id, true),
            23 => window::maximize(id, false),
            24 => window::minimize(id, true).chain(
                Task::perform(
                    async { tokio::time::sleep(std::time::Duration::from_secs(2)).await },
                    |()| (),
                )
                .then(move |()| window::minimize(id, false)),
            ),
            _ => Task::none(),
        }
    }

    fn seek(&self, target_ns: i64) {
        self.surface
            .seek_requested_ns
            .store(now_ns(), Ordering::Release);
        self.surface
            .audio
            .video_ready
            .store(false, Ordering::Release);
        self.surface.audio.reset_clock();
        self.surface
            .audio
            .requested_generation
            .fetch_add(1, Ordering::AcqRel);
        let _ = self.seeks.send(Seek { target_ns });
    }

    fn write_report(&self) {
        let Some(report) = self.surface.metrics.report(
            30.0,
            !self.options.disturb && self.options.seek_storm == 0 && self.options.video.is_some(),
        ) else {
            return;
        };
        let json = serde_json::to_string_pretty(&report).unwrap_or_default();
        println!(
            "underruns: {} of {} callbacks, last {} ms before exit\n{json}",
            self.surface.audio.underruns.load(Ordering::Relaxed),
            self.surface.audio.callbacks.load(Ordering::Relaxed),
            (now_ns() - self.surface.audio.last_underrun_ns.load(Ordering::Relaxed)) / 1_000_000
        );
        if let Some(path) = &self.options.report
            && let Err(error) = std::fs::write(path, json)
        {
            eprintln!("report: {error}");
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let video = shader(VideoViewport(Arc::clone(&self.surface)))
            .width(Fill)
            .height(Fill);
        let side = column![
            text("Refinar con IA").size(18),
            text_input("Escribe aquí: más dinámico…", &self.typed).on_input(Message::Typed),
        ]
        .spacing(10)
        .padding(12)
        .width(280);
        column![
            row![video, side].height(Fill),
            canvas(TimelineView(&self.timeline)).width(Fill).height(290),
        ]
        .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            window::frames().map(Message::Frame),
            window::open_events().map(Message::Opened),
        ])
    }
}

fn save(path: &PathBuf, shot: &window::Screenshot) -> anyhow::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&shot.rgba)?;
    Ok(())
}

fn main() -> iced::Result {
    env_logger::init();
    let options = Options::parse();
    iced::application(move || App::new(options.clone()), App::update, App::view)
        .title("Spike Iced")
        .subscription(App::subscription)
        .window_size(Size::new(1280.0, 800.0))
        .run()
}
