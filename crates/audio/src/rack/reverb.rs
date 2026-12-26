use domain::Reverb;

const COMBS: [usize; 8] = [1215, 1293, 1390, 1476, 1548, 1623, 1695, 1760];
const DIFFUSERS: [usize; 4] = [605, 480, 371, 245];
const APART: usize = 25;
const DIFFUSION: f32 = 0.5;
const DAMPING: f32 = 0.25;
const SILENT: f32 = 1e-15;

fn settled(value: f32) -> f32 {
    if value.abs() < SILENT { 0.0 } else { value }
}

#[derive(Debug)]
struct Delay {
    samples: Vec<f32>,
    at: usize,
}

impl Delay {
    fn new(length: usize) -> Self {
        Self {
            samples: vec![0.0; length],
            at: 0,
        }
    }

    fn swap(&mut self, renew: impl FnOnce(f32) -> f32) {
        let slot = &mut self.samples[self.at];
        *slot = settled(renew(*slot));
        self.at += 1;
        if self.at == self.samples.len() {
            self.at = 0;
        }
    }
}

#[derive(Debug)]
struct Comb {
    delay: Delay,
    feedback: f32,
    dull: f32,
}

impl Comb {
    #[expect(
        clippy::cast_precision_loss,
        reason = "delays are a few thousand samples"
    )]
    fn new(length: usize, seconds: f32) -> Self {
        let trips = seconds.max(0.05) * 48_000.0 / length as f32;
        Self {
            delay: Delay::new(length),
            feedback: 10_f32.powf(-3.0 / trips),
            dull: 0.0,
        }
    }

    fn step(&mut self, input: f32) -> f32 {
        let (feedback, dull) = (self.feedback, &mut self.dull);
        let mut heard = 0.0;
        self.delay.swap(|old| {
            heard = old;
            *dull = settled(old + (*dull - old) * DAMPING);
            input + *dull * feedback
        });
        heard
    }
}

#[derive(Debug)]
struct Side {
    combs: Vec<Comb>,
    diffusers: Vec<Delay>,
}

impl Side {
    fn new(seconds: f32, apart: usize) -> Self {
        let combs = COMBS.map(|length| Comb::new(length + apart, seconds));
        let diffusers = DIFFUSERS.map(|length| Delay::new(length + apart));
        Self {
            combs: combs.into(),
            diffusers: diffusers.into(),
        }
    }

    fn step(&mut self, input: f32) -> f32 {
        let mut value = self.combs.iter_mut().map(|comb| comb.step(input)).sum();
        for delay in &mut self.diffusers {
            let mut heard = 0.0;
            delay.swap(|old| {
                let kept = value + old * DIFFUSION;
                heard = old - kept * DIFFUSION;
                kept
            });
            value = heard;
        }
        value
    }
}

#[derive(Debug)]
pub(super) struct Room {
    sides: [Side; 2],
    dry: f32,
    wet: f32,
}

impl Room {
    pub(super) const LONGEST: usize = 4000;

    pub(super) fn new(reverb: Reverb) -> Self {
        let sides = [0, APART].map(|apart| Side::new(reverb.seconds, apart));
        let combs = sides[0].combs.iter();
        let energy: f32 = combs
            .map(|comb| 1.0 / (1.0 - comb.feedback * comb.feedback))
            .sum();
        let turn = reverb.amount.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
        Self {
            sides,
            dry: turn.cos(),
            wet: turn.sin() / energy.sqrt(),
        }
    }

    pub(super) fn process(&mut self, samples: &mut [[f32; 2]]) {
        for frame in samples {
            let input = f32::midpoint(frame[0], frame[1]);
            let [left, right] = &mut self.sides;
            let heard = [left.step(input), right.step(input)];
            *frame = [0, 1].map(|side| frame[side] * self.dry + heard[side] * self.wet);
        }
    }
}
