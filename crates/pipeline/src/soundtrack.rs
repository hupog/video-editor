use crate::mixer::{Mixer, Scene, Unreadable};
use audio::{SoundBlock, SoundFeed};
use domain::{Asset, AssetId, CancelFlag, MediaError, Timeline};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

const BLOCKS_AHEAD: usize = 40;
const BLOCKS_BEHIND: usize = 4;
const PAUSE: Duration = Duration::from_millis(15);

#[derive(Clone)]
pub(crate) struct SoundRequest {
    timeline: Arc<Timeline>,
    assets: Arc<HashMap<AssetId, Asset>>,
    cancel: CancelFlag,
}

pub(crate) struct SoundOrders {
    sender: Sender<SoundRequest>,
    latest: Option<SoundRequest>,
}

impl SoundOrders {
    pub(crate) const fn new(sender: Sender<SoundRequest>) -> Self {
        Self {
            sender,
            latest: None,
        }
    }

    pub(crate) fn show(&mut self, timeline: Arc<Timeline>, assets: Arc<HashMap<AssetId, Asset>>) {
        self.stop();
        let request = SoundRequest {
            timeline,
            assets,
            cancel: CancelFlag::default(),
        };
        if self.sender.send(request.clone()).is_err() {
            tracing::error!("the sound thread is not running");
        }
        self.latest = Some(request);
    }

    pub(crate) fn again(&mut self) {
        if let Some(latest) = &self.latest {
            self.show(Arc::clone(&latest.timeline), Arc::clone(&latest.assets));
        }
    }

    fn stop(&self) {
        if let Some(latest) = &self.latest {
            latest.cancel.cancel();
        }
    }
}

impl Drop for SoundOrders {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn feed_sound(requests: &Receiver<SoundRequest>, mut feed: SoundFeed) {
    let mut request = requests.recv().ok();
    while let Some(shown) = request {
        request = feed_scene(&shown, requests, &mut feed);
    }
}

struct Run<'a> {
    mixer: Mixer<'a>,
    first: usize,
    blocks: VecDeque<Arc<SoundBlock>>,
    finished: bool,
}

impl<'a> Run<'a> {
    fn starting(scene: Scene<'a>, block: usize) -> Self {
        Self {
            mixer: Mixer::starting(scene, block),
            first: block,
            blocks: VecDeque::new(),
            finished: false,
        }
    }

    fn reaches(&self, block: usize) -> bool {
        (self.first..=self.first + self.blocks.len()).contains(&block)
    }

    fn is_ready(&self, playing: usize) -> bool {
        self.finished || self.first + self.blocks.len() > playing + 1
    }

    fn is_full(&self, playing: usize) -> bool {
        self.finished || self.first + self.blocks.len() >= playing + BLOCKS_AHEAD
    }

    fn extend(&mut self, playing: usize) {
        match self.mixer.next_measured() {
            Ok(Some(block)) => self.blocks.push_back(Arc::new(block)),
            Ok(None) => self.finished = true,
            Err(MediaError::Cancelled) => {}
            Err(error) => {
                tracing::warn!(%error, "the sound could not be prepared");
                self.finished = true;
            }
        }
        while self.first + BLOCKS_BEHIND < playing && self.blocks.pop_front().is_some() {
            self.first += 1;
        }
    }
}

fn feed_scene(
    request: &SoundRequest,
    requests: &Receiver<SoundRequest>,
    feed: &mut SoundFeed,
) -> Option<SoundRequest> {
    let scene = Scene {
        timeline: &request.timeline,
        assets: &request.assets,
        unreadable: Unreadable::Silence,
        cancel: &request.cancel,
        metered: true,
    };
    let mut run = Run::starting(scene, feed.block());
    loop {
        let playing = feed.block();
        if !run.reaches(playing) {
            run = Run::starting(scene, playing);
        }
        let wait = if run.is_full(playing) {
            feed.release_old();
            PAUSE
        } else {
            run.extend(playing);
            if request.cancel.is_cancelled() {
                return requests.recv().ok();
            }
            if !run.is_ready(playing) {
                continue;
            }
            feed.publish(run.first, run.blocks.iter().cloned().collect());
            Duration::ZERO
        };
        match requests.recv_timeout(wait) {
            Ok(newer) => return Some(requests.try_iter().last().unwrap_or(newer)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::tests::{Studio, clip, recorded};
    use audio::AudioOutput;
    use domain::{Animated, EditCommand, TrackState};
    use std::sync::mpsc::channel;
    use std::time::Instant;

    fn wait_for(output: &AudioOutput, level: Option<f32>) -> Duration {
        let started = Instant::now();
        loop {
            let ready = output.ready_sample().map(|sample| sample[0]);
            let same = match (ready, level) {
                (Some(ready), Some(level)) => (ready - level).abs() < 0.01,
                (ready, level) => ready == level,
            };
            if same {
                return started.elapsed();
            }
            assert!(
                started.elapsed() < Duration::from_secs(3),
                "{ready:?} is ready instead of {level:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_cancelled_request_keeps_what_was_ready_until_the_next_one() {
        let (mut studio, recordings) = Studio::new(|folder| {
            let tone = |level| vec![level; 480_000];
            let quiet = recorded(folder, "quiet.wav", 48_000, 2, &tone(6553));
            let loud = recorded(folder, "loud.wav", 48_000, 2, &tone(13_106));
            vec![quiet, loud]
        });
        studio.track(
            TrackState::default(),
            vec![clip(&recordings[0], 0, 5000, 0, (1, 1))],
        );
        let assets = Arc::new(studio.assets.clone());
        let output = AudioOutput::open();
        let feed = output.feed();
        let (sender, requests) = channel();
        let feeding = std::thread::spawn(move || feed_sound(&requests, feed));
        let mut orders = SoundOrders::new(sender);
        orders.show(Arc::new(studio.timeline.clone()), Arc::clone(&assets));
        wait_for(&output, Some(0.2));

        let track = studio.timeline.tracks()[0].id;
        let first = studio.timeline.tracks()[0].clips[0].id;
        studio.edit(&[
            EditCommand::RemoveClips {
                clips: vec![first],
                ripple: false,
            },
            EditCommand::AddClips {
                clips: vec![(track, clip(&recordings[1], 0, 5000, 0, (1, 1)))],
                placement: domain::Placement::Strict,
            },
        ]);
        let cancelled = SoundRequest {
            timeline: Arc::new(studio.timeline.clone()),
            assets,
            cancel: CancelFlag::default(),
        };
        cancelled.cancel.cancel();
        orders.sender.send(cancelled.clone()).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!((output.ready_sample().unwrap()[0] - 0.2).abs() < 0.01);
        orders.show(cancelled.timeline, cancelled.assets);
        wait_for(&output, Some(0.4));
        drop(orders);
        feeding.join().unwrap();
    }

    #[test]
    fn a_newer_order_stops_the_reading_of_the_one_before() {
        let (studio, _) = Studio::new(|_| Vec::new());
        let (sender, requests) = channel();
        let mut orders = SoundOrders::new(sender);
        let show = |orders: &mut SoundOrders| {
            let timeline = Arc::new(studio.timeline.clone());
            orders.show(timeline, Arc::new(studio.assets.clone()));
            requests.recv().unwrap()
        };
        let first = show(&mut orders);
        let second = show(&mut orders);
        assert!(first.cancel.is_cancelled() && !second.cancel.is_cancelled());
        orders.again();
        let third = requests.recv().unwrap();
        assert!(second.cancel.is_cancelled() && !third.cancel.is_cancelled());
        assert!(Arc::ptr_eq(&second.timeline, &third.timeline));
        drop(orders);
        assert!(third.cancel.is_cancelled());
    }

    #[test]
    fn a_seek_and_an_edit_replace_what_was_ready() {
        let (mut studio, recordings) = Studio::new(|folder| {
            let steps: Vec<i16> = (0..60_i16)
                .flat_map(|second| vec![(second / 20 + 1) * 6553; 96_000])
                .collect();
            vec![recorded(folder, "steps.wav", 48_000, 2, &steps)]
        });
        let mut steps = clip(&recordings[0], 0, 60_000, 0, (1, 1));
        studio.track(TrackState::default(), vec![steps.clone()]);
        let output = AudioOutput::open();
        let feed = output.feed();
        let (sender, requests) = channel();
        let feeding = std::thread::spawn(move || feed_sound(&requests, feed));
        let assets = Arc::new(studio.assets.clone());
        let mut orders = SoundOrders::new(sender);
        let mut show = |studio: &Studio| {
            let timeline = Arc::new(studio.timeline.clone());
            orders.show(timeline, Arc::clone(&assets));
        };

        show(&studio);
        println!("ready in {:?}", wait_for(&output, Some(0.2)));
        output.seek_ns(50_000_000_000);
        println!("after a seek in {:?}", wait_for(&output, Some(0.6)));
        output.seek_ns(30_000_000_000);
        println!("after going back in {:?}", wait_for(&output, Some(0.4)));

        steps.sound.gain_db = Animated::Fixed(-20.0);
        studio.edit(&[EditCommand::SetSound {
            clip: steps.id,
            sound: steps.sound,
        }]);
        show(&studio);
        println!("after an edit in {:?}", wait_for(&output, Some(0.04)));
        studio.edit(&[EditCommand::RemoveClips {
            clips: vec![steps.id],
            ripple: false,
        }]);
        show(&studio);
        wait_for(&output, None);
        drop(orders);
        feeding.join().unwrap();
    }
}
