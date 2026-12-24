use serde::Serialize;
use std::sync::Mutex;

#[derive(Default)]
struct Samples {
    recording: bool,
    frame_intervals_ms: Vec<f64>,
    canvas_draw_ms: Vec<f64>,
    compose_ms: Vec<f64>,
    sync_offset_ms: Vec<f64>,
    seek_recovery_ms: Vec<f64>,
    video_shown: u64,
    layer_frames: u64,
    layer_misses: u64,
    first_pts_ns: Option<i64>,
    last_pts_ns: i64,
}

#[derive(Default)]
pub struct Metrics {
    samples: Mutex<Samples>,
}

#[derive(Serialize)]
pub struct Summary {
    pub count: usize,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

#[derive(Serialize)]
pub struct Report {
    pub frame_intervals_ms: Summary,
    pub canvas_draw_ms: Summary,
    pub compose_ms: Summary,
    pub sync_offset_abs_ms: Summary,
    pub sync_offset_mean_ms: f64,
    pub seek_recovery_ms: Summary,
    pub layer_frames: u64,
    pub layer_misses: u64,
    pub video_shown: u64,
    pub video_expected: u64,
    pub video_dropped_percent: f64,
}

fn summarize(values: &[f64]) -> Summary {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |quantile: f64| {
        let index = (sorted.len().saturating_sub(1) as f64 * quantile).round() as usize;
        sorted.get(index).copied().unwrap_or(0.0)
    };
    Summary {
        count: sorted.len(),
        p50: at(0.5),
        p95: at(0.95),
        p99: at(0.99),
        max: at(1.0),
    }
}

impl Metrics {
    fn record(&self, action: impl FnOnce(&mut Samples)) {
        if let Ok(mut samples) = self.samples.lock()
            && samples.recording
        {
            action(&mut samples);
        }
    }

    pub fn start(&self) {
        if let Ok(mut samples) = self.samples.lock() {
            samples.recording = true;
        }
    }

    pub fn frame_interval(&self, ms: f64) {
        self.record(|samples| samples.frame_intervals_ms.push(ms));
    }

    pub fn canvas_draw(&self, ms: f64) {
        self.record(|samples| samples.canvas_draw_ms.push(ms));
    }

    pub fn layer(&self, on_time: bool) {
        self.record(|samples| {
            samples.layer_frames += 1;
            samples.layer_misses += u64::from(!on_time);
        });
    }

    pub fn compose(&self, ms: f64) {
        self.record(|samples| samples.compose_ms.push(ms));
    }

    pub fn seek_recovered(&self, ms: f64) {
        self.record(|samples| samples.seek_recovery_ms.push(ms));
    }

    pub fn video_frame(&self, pts_ns: i64, offset_ms: Option<f64>) {
        self.record(|samples| {
            samples.video_shown += 1;
            samples.first_pts_ns.get_or_insert(pts_ns);
            samples.last_pts_ns = pts_ns;
            samples.sync_offset_ms.extend(offset_ms);
        });
    }

    pub fn report(&self, video_fps: f64, contiguous: bool) -> Option<Report> {
        let samples = self.samples.lock().ok()?;
        let expected = match samples.first_pts_ns {
            Some(first) if contiguous => {
                ((samples.last_pts_ns - first) as f64 / 1e9 * video_fps).round() as u64 + 1
            }
            _ => samples.video_shown,
        };
        let absolute: Vec<f64> = samples.sync_offset_ms.iter().map(|v| v.abs()).collect();
        let mean =
            samples.sync_offset_ms.iter().sum::<f64>() / samples.sync_offset_ms.len().max(1) as f64;
        let dropped = expected.saturating_sub(samples.video_shown);
        Some(Report {
            frame_intervals_ms: summarize(&samples.frame_intervals_ms),
            canvas_draw_ms: summarize(&samples.canvas_draw_ms),
            compose_ms: summarize(&samples.compose_ms),
            sync_offset_abs_ms: summarize(&absolute),
            sync_offset_mean_ms: mean,
            seek_recovery_ms: summarize(&samples.seek_recovery_ms),
            layer_frames: samples.layer_frames,
            layer_misses: samples.layer_misses,
            video_shown: samples.video_shown,
            video_expected: expected,
            video_dropped_percent: dropped as f64 * 100.0 / expected.max(1) as f64,
        })
    }
}
