use crate::SharedServices;
use contracts::PlaybackStateDto;
use iced::{Subscription, time, window};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use video_surface::VideoSurface;

const PAUSE: Duration = Duration::from_millis(8);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shown {
    state: PlaybackStateDto,
    picture: Option<u64>,
    colors: Option<u64>,
}

#[derive(Clone)]
pub(crate) struct Watch {
    services: SharedServices,
    surface: Arc<dyn VideoSurface>,
    shown: Arc<Mutex<Option<Shown>>>,
}

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.shown).hash(state);
    }
}

impl Watch {
    pub(crate) fn new(services: SharedServices, surface: Arc<dyn VideoSurface>) -> Self {
        Self {
            services,
            surface,
            shown: Arc::default(),
        }
    }

    pub(crate) fn frames(&self, playing: bool) -> Subscription<()> {
        if playing {
            return window::frames().map(|_| ());
        }
        time::every(PAUSE)
            .with(self.clone())
            .filter_map(|(watch, _)| watch.has_changed().then_some(()))
    }

    pub(crate) fn look_again(&self) {
        *self.shown() = None;
    }

    pub(crate) fn has_changed(&self) -> bool {
        let current = Shown {
            state: self.services.state(),
            picture: self.surface.latest_frame().map(|frame| frame.sequence),
            colors: self.surface.latest_sample().map(|sample| sample.sequence),
        };
        self.shown().replace(current) != Some(current)
    }

    fn shown(&self) -> MutexGuard<'_, Option<Shown>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract_tests::FakeServices;
    use contracts::PlaybackService;
    use std::sync::atomic::{AtomicU64, Ordering};
    use video_surface::{GpuHandle, SurfaceFrame, SurfaceSample};

    #[derive(Default)]
    struct Colors(AtomicU64);

    impl VideoSurface for Colors {
        fn attach(&self, _: GpuHandle) {}

        fn latest_frame(&self) -> Option<SurfaceFrame> {
            None
        }

        fn watch_colors(&self, _: bool) {}

        fn latest_sample(&self) -> Option<Arc<SurfaceSample>> {
            Some(Arc::new(SurfaceSample {
                rgba: Vec::new(),
                sequence: self.0.load(Ordering::Relaxed),
            }))
        }
    }

    #[test]
    fn the_screen_is_drawn_again_only_after_a_change() {
        let services = Arc::new(FakeServices::default());
        let surface = Arc::new(Colors::default());
        let shared = Arc::clone(&services) as SharedServices;
        let watch = Watch::new(shared, Arc::clone(&surface) as Arc<dyn VideoSurface>);
        let after = |change: &dyn Fn()| {
            change();
            [watch.has_changed(), watch.has_changed()]
        };
        assert_eq!(after(&|| {}), [true, false]);
        assert_eq!(after(&|| services.seek(7)), [true, false]);
        assert_eq!(after(&|| services.play()), [true, false]);
        assert_eq!(after(&|| services.pause()), [true, false]);
        let measured = || surface.0.store(1, Ordering::Relaxed);
        assert_eq!(after(&measured), [true, false]);
        assert_eq!(after(&|| watch.look_again()), [true, false]);
    }
}
