use crate::mixer::{Mixer, Unreadable};
use crate::painter::Painter;
use audio::AudioOutput;
use domain::{
    Asset, AssetId, CancelFlag, LightCopies, PlaybackEngine, PlaybackState, TICKS_PER_SECOND,
    TimeCode, Timeline,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use video_surface::{DeviceLostReason, GpuHandle, SurfaceFrame, SurfaceSample, VideoSurface};

const DISPLAY_DELAY_NS: i64 = 16_000_000;
const PREPARE_AHEAD: TimeCode = TimeCode::from_millis(1000);
const TICK: Duration = Duration::from_millis(2);
const SAMPLE_PAUSE: Duration = Duration::from_millis(100);
const IDLE: Duration = Duration::from_millis(200);

type Assets = HashMap<AssetId, Asset>;

enum Command {
    Attach(GpuHandle),
    Show(Arc<Timeline>, Arc<Assets>, Arc<Assets>),
    Mixed(u64, Vec<[f32; 2]>),
    Play,
    Pause,
    Seek(TimeCode),
    WatchColors(bool),
}

#[derive(Default)]
struct Status {
    state: PlaybackState,
    frame: Option<SurfaceFrame>,
    sample: Option<Arc<SurfaceSample>>,
}

pub struct Player {
    commands: Mutex<Sender<Command>>,
    status: Arc<Mutex<Status>>,
    is_lost: Arc<AtomicBool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Default for Player {
    fn default() -> Self {
        Self::new(PathBuf::default())
    }
}

impl Player {
    pub fn new(fonts: PathBuf) -> Self {
        let (sender, receiver) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = Arc::clone(&status);
        let mixed = sender.clone();
        std::thread::spawn(move || Engine::new(shared, mixed, fonts).run(&receiver));
        Self {
            commands: Mutex::new(sender),
            status,
            is_lost: Arc::default(),
        }
    }
}

fn is_failure(reason: DeviceLostReason) -> bool {
    reason != DeviceLostReason::Destroyed
}

impl Player {
    fn send(&self, command: Command) {
        if lock(&self.commands).send(command).is_err() {
            tracing::error!("the playback thread is not running");
        }
    }
}

impl PlaybackEngine for Player {
    fn show(&self, timeline: Arc<Timeline>, assets: Assets, light: LightCopies) {
        let mut pictures = assets.clone();
        for (id, path) in light {
            if let Some(asset) = pictures.get_mut(&id) {
                asset.path = path;
            }
        }
        self.send(Command::Show(
            timeline,
            Arc::new(assets),
            Arc::new(pictures),
        ));
    }

    fn play(&self) {
        self.send(Command::Play);
    }

    fn pause(&self) {
        self.send(Command::Pause);
    }

    fn seek(&self, to: TimeCode) {
        lock(&self.status).state.position = to;
        self.send(Command::Seek(to));
    }

    fn state(&self) -> PlaybackState {
        lock(&self.status).state
    }
}

impl VideoSurface for Player {
    fn attach(&self, gpu: GpuHandle) {
        let is_lost = Arc::clone(&self.is_lost);
        gpu.device.set_device_lost_callback(move |reason, _| {
            if is_failure(reason) {
                tracing::error!("the graphics card stopped responding");
                is_lost.store(true, Ordering::Release);
            }
        });
        self.send(Command::Attach(gpu));
    }

    fn latest_frame(&self) -> Option<SurfaceFrame> {
        lock(&self.status).frame.clone()
    }

    fn watch_colors(&self, watching: bool) {
        self.send(Command::WatchColors(watching));
    }

    fn latest_sample(&self) -> Option<Arc<SurfaceSample>> {
        lock(&self.status).sample.clone()
    }

    fn is_lost(&self) -> bool {
        self.is_lost.load(Ordering::Acquire)
    }
}

struct Engine {
    status: Arc<Mutex<Status>>,
    output: AudioOutput,
    gpu: Option<GpuHandle>,
    fonts: PathBuf,
    painter: Option<Painter>,
    scene: Option<(Arc<Timeline>, Arc<Assets>)>,
    mixing: (Sender<Request>, u64),
    playing: bool,
    drawn: Option<TimeCode>,
    sequence: u64,
    watching: bool,
    sampled: Option<Instant>,
}

type Request = (u64, Arc<Timeline>, Arc<Assets>);

fn nanos(time: TimeCode) -> i64 {
    let value = i128::from(time.ticks()) * 1_000_000_000 / i128::from(TICKS_PER_SECOND);
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn time(nanos: i64) -> TimeCode {
    let ticks = i128::from(nanos) * i128::from(TICKS_PER_SECOND) / 1_000_000_000;
    TimeCode::from_ticks(i64::try_from(ticks).unwrap_or(i64::MAX))
}

fn mix_requests(requests: &Receiver<Request>, results: &Sender<Command>) {
    let mut mixer = Mixer::default();
    while let Ok(mut request) = requests.recv() {
        while let Ok(newer) = requests.try_recv() {
            request = newer;
        }
        let (generation, timeline, assets) = request;
        match mixer.mix(
            &timeline,
            &assets,
            Unreadable::Silence,
            &CancelFlag::default(),
        ) {
            Ok(mix) => {
                if results.send(Command::Mixed(generation, mix)).is_err() {
                    return;
                }
            }
            Err(error) => tracing::warn!(%error, "the sound could not be prepared"),
        }
    }
}

impl Engine {
    fn new(status: Arc<Mutex<Status>>, results: Sender<Command>, fonts: PathBuf) -> Self {
        let (requests, received) = channel();
        std::thread::spawn(move || mix_requests(&received, &results));
        Self {
            status,
            output: AudioOutput::open(),
            gpu: None,
            fonts,
            painter: None,
            scene: None,
            mixing: (requests, 0),
            playing: false,
            drawn: None,
            sequence: 0,
            watching: false,
            sampled: None,
        }
    }

    fn run(mut self, commands: &Receiver<Command>) {
        loop {
            let wait = if self.playing { TICK } else { IDLE };
            match commands.recv_timeout(wait) {
                Ok(command) => {
                    self.handle(command);
                    while let Ok(command) = commands.try_recv() {
                        self.handle(command);
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.output.release_old_mixes(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.present();
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Attach(gpu) => {
                self.gpu = Some(gpu);
                self.painter = None;
                self.drawn = None;
            }
            Command::Show(timeline, assets, pictures) => {
                self.mixing.1 += 1;
                let request = (self.mixing.1, Arc::clone(&timeline), assets);
                if self.mixing.0.send(request).is_err() {
                    tracing::error!("the sound thread is not running");
                }
                self.scene = Some((timeline, pictures));
                self.drawn = None;
            }
            Command::Mixed(generation, mix) => {
                if generation == self.mixing.1 {
                    self.output.set_mix(mix);
                }
            }
            Command::WatchColors(watching) => {
                self.watching = watching;
                self.sampled = None;
                self.drawn = None;
            }
            Command::Play => {
                let ended = self.scene.as_ref().is_some_and(|(timeline, _)| {
                    time(self.output.position_ns(0)) >= timeline.duration()
                });
                if ended {
                    self.output.seek_ns(0);
                }
                self.playing = true;
                self.output.set_playing(true);
            }
            Command::Pause => {
                let now = time(self.output.position_ns(0));
                let shown = self.scene.as_ref().map_or(now, |(timeline, _)| {
                    let frame = timeline.canvas().frame_rate.snap(now);
                    frame.min(timeline.duration())
                });
                self.pause_at(shown);
            }
            Command::Seek(to) => {
                self.output.seek_ns(nanos(to));
                self.drawn = None;
            }
        }
    }

    fn pause_at(&mut self, position: TimeCode) {
        self.playing = false;
        self.output.set_playing(false);
        self.output.seek_ns(nanos(position));
        self.drawn = None;
    }

    fn present(&mut self) {
        let Some((timeline, assets)) = self.scene.clone() else {
            return;
        };
        let ahead = if self.playing { DISPLAY_DELAY_NS } else { 0 };
        let now = time(self.output.position_ns(ahead));
        if self.playing && now >= timeline.duration() {
            self.pause_at(timeline.duration());
        }
        let canvas = timeline.canvas();
        let frame = canvas.frame_rate.snap(now.min(timeline.duration()));
        let last = timeline.duration() - canvas.frame_rate.frame_duration();
        let frame = frame.min(last.max(TimeCode::ZERO));
        self.report(now.min(timeline.duration()));
        if self.drawn == Some(frame) {
            return;
        }
        let size = (canvas.width, canvas.height);
        if self
            .painter
            .as_ref()
            .is_some_and(|painter| painter.size() != size)
        {
            self.painter = None;
        }
        let Some(gpu) = &self.gpu else {
            return;
        };
        let painter = self
            .painter
            .get_or_insert_with(|| Painter::new(gpu.clone(), size, &self.fonts));
        let started = Instant::now();
        if let Err(error) = painter.compose(&timeline, &assets, frame) {
            tracing::warn!(%error, "a frame could not be drawn");
        }
        if self.playing {
            painter.prepare(&timeline, &assets, frame + PREPARE_AHEAD);
        }
        tracing::trace!(elapsed = ?started.elapsed(), "frame drawn");
        self.drawn = Some(frame);
        self.sequence += 1;
        let surface = painter.surface(self.sequence);
        lock(&self.status).frame = Some(surface);
        let recent = |at: Instant| self.playing && at.elapsed() < SAMPLE_PAUSE;
        if !self.watching || self.sampled.is_some_and(recent) {
            return;
        }
        self.sampled = Some(Instant::now());
        match painter.sample() {
            Ok(rgba) => {
                let sequence = self.sequence;
                lock(&self.status).sample = Some(Arc::new(SurfaceSample { rgba, sequence }));
            }
            Err(error) => tracing::warn!(%error, "the colors could not be measured"),
        }
    }

    fn report(&self, position: TimeCode) {
        lock(&self.status).state = PlaybackState {
            playing: self.playing,
            position,
        };
    }
}
