use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::time::Instant;

static EPOCH: OnceLock<Instant> = OnceLock::new();
const UNSET: i64 = i64::MIN;

pub fn now_ns() -> i64 {
    i64::try_from(EPOCH.get_or_init(Instant::now).elapsed().as_nanos()).unwrap_or(i64::MAX)
}

pub struct AudioShared {
    pub requested_generation: AtomicU64,
    pub flushing_generation: AtomicU64,
    pub flushed_generation: AtomicU64,
    pub base_pts_ns: AtomicI64,
    pub video_ready: AtomicBool,
    pub underruns: AtomicU64,
    pub last_underrun_ns: AtomicI64,
    pub callbacks: AtomicU64,
    media_minus_wall_ns: AtomicI64,
}

impl AudioShared {
    pub fn new() -> Self {
        Self {
            requested_generation: AtomicU64::new(0),
            flushing_generation: AtomicU64::new(0),
            flushed_generation: AtomicU64::new(0),
            base_pts_ns: AtomicI64::new(0),
            video_ready: AtomicBool::new(false),
            underruns: AtomicU64::new(0),
            last_underrun_ns: AtomicI64::new(0),
            callbacks: AtomicU64::new(0),
            media_minus_wall_ns: AtomicI64::new(UNSET),
        }
    }

    pub fn reset_clock(&self) {
        self.media_minus_wall_ns.store(UNSET, Ordering::Release);
    }

    pub fn observe(&self, media_ns: i64, wall_ns: i64) {
        let measured = media_ns - wall_ns;
        let previous = self.media_minus_wall_ns.load(Ordering::Acquire);
        let next = if previous == UNSET || (measured - previous).abs() > 20_000_000 {
            measured
        } else {
            previous + (measured - previous) / 10
        };
        self.media_minus_wall_ns.store(next, Ordering::Release);
    }

    pub fn media_time_at(&self, wall_ns: i64) -> Option<i64> {
        let offset = self.media_minus_wall_ns.load(Ordering::Acquire);
        (offset != UNSET).then_some(offset + wall_ns)
    }
}
