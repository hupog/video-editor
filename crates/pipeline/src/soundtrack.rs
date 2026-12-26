use crate::mixer::{Mixer, Scene, Unreadable};
use audio::{SoundBlock, SoundFeed};
use domain::{Asset, AssetId, CancelFlag, Timeline};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const BLOCKS_AHEAD: usize = 40;
const BLOCKS_BEHIND: usize = 4;
const PAUSE: Duration = Duration::from_millis(15);

pub(crate) type SoundRequest = (Arc<Timeline>, Arc<HashMap<AssetId, Asset>>);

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
    (timeline, assets): &SoundRequest,
    requests: &Receiver<SoundRequest>,
    feed: &mut SoundFeed,
) -> Option<SoundRequest> {
    let cancel = CancelFlag::default();
    let scene = Scene {
        timeline,
        assets,
        unreadable: Unreadable::Silence,
        cancel: &cancel,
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
            if !run.is_ready(playing) {
                continue;
            }
            feed.publish(run.first, run.blocks.iter().cloned().collect());
            Duration::ZERO
        };
        match requests.recv_timeout(wait) {
            Ok(request) => return Some(requests.try_iter().last().unwrap_or(request)),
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
        let show = |studio: &Studio| {
            let timeline = Arc::new(studio.timeline.clone());
            sender.send((timeline, Arc::clone(&assets))).unwrap();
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
        drop(sender);
        feeding.join().unwrap();
    }
}
