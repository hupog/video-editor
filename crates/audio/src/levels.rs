use domain::TrackId;

pub const LEVEL_WINDOW: usize = 2400;

pub type Peak = [f32; 2];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockLevels {
    pub tracks: Vec<(TrackId, Vec<Peak>)>,
    pub master: Vec<Peak>,
}

#[derive(Debug, Default)]
pub struct SoundBlock {
    pub samples: Vec<[f32; 2]>,
    pub levels: BlockLevels,
}

pub fn peaks(samples: &[[f32; 2]]) -> Vec<Peak> {
    let highest = |found: Peak, frame: &[f32; 2]| {
        [found[0].max(frame[0].abs()), found[1].max(frame[1].abs())]
    };
    samples
        .chunks(LEVEL_WINDOW)
        .map(|window| window.iter().fold([0.0; 2], highest))
        .collect()
}

impl BlockLevels {
    pub(crate) fn at(&self, frame: usize) -> (Vec<(TrackId, Peak)>, Peak) {
        let window = frame / LEVEL_WINDOW;
        let own = |peaks: &[Peak]| peaks.get(window).copied().unwrap_or_default();
        let tracks = self.tracks.iter();
        let tracks = tracks.map(|(id, peaks)| (*id, own(peaks))).collect();
        (tracks, own(&self.master))
    }
}
