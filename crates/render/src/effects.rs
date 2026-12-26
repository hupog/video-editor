use crate::grades::{ActiveStep, GradePass};
use bytemuck::{Pod, Zeroable};
use domain::{
    BlendMode, ColorStep, ColorStepId, Effect, EffectKind, EffectParameter, Steadied, TimeCode,
    TransitionKind,
};
use std::f32::consts::TAU;

const LARGEST_BLUR: f32 = 0.06;
const SHARP_BLUR: f32 = 3.0;
const WIDEST_KERNEL: f32 = 6.0;
const UNSEEN_BLUR: f32 = 0.1;
pub(crate) const LEVELS: usize = 4;
const SAMPLES: f32 = 12.0;
const GRAINS_PER_SECOND: f32 = 24.0;

#[derive(Clone, Debug, PartialEq)]
pub enum ActiveEffect {
    Drawn(DrawnEffect),
    Graded(Box<ActiveStep>),
}

impl ActiveEffect {
    pub fn at(effect: &Effect, elapsed: TimeCode) -> Self {
        Self::Drawn(DrawnEffect::at(effect, elapsed))
    }

    pub fn graded(step: &ColorStep, elapsed: TimeCode, steadied: Option<Steadied>) -> Self {
        Self::Graded(Box::new(ActiveStep::at(step, elapsed, steadied)))
    }

    pub(crate) fn is_seen(&self) -> bool {
        match self {
            Self::Drawn(_) => true,
            Self::Graded(step) => step.is_seen(),
        }
    }

    pub(crate) fn reveal(&mut self, step: ColorStepId) -> bool {
        match self {
            Self::Drawn(_) => false,
            Self::Graded(own) => own.reveal(step),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrawnEffect {
    kind: EffectKind,
    values: Vec<(EffectParameter, f32)>,
    colors: [[f32; 3]; 2],
    seconds: f32,
}

impl DrawnEffect {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "random movement needs no more than f32 precision"
    )]
    fn at(effect: &Effect, elapsed: TimeCode) -> Self {
        let settings = effect.kind.settings().iter();
        let linear = |value: u8| {
            let signal = f32::from(value) / 255.0;
            if signal <= 0.04045 {
                signal / 12.92
            } else {
                ((signal + 0.055) / 1.055).powf(2.4)
            }
        };
        Self {
            kind: effect.kind,
            values: settings
                .map(|setting| (setting.parameter, effect.sample(setting.parameter, elapsed)))
                .collect(),
            colors: [0, 1].map(|index| effect.color(index).map(linear)),
            seconds: elapsed.as_seconds() as f32,
        }
    }

    fn value(&self, parameter: EffectParameter) -> f32 {
        let found = self.values.iter().find(|(known, _)| *known == parameter);
        found.map_or(0.0, |(_, value)| *value)
    }

    fn share(&self, parameter: EffectParameter) -> f32 {
        self.value(parameter) / 100.0
    }

    fn amount(&self) -> f32 {
        self.share(EffectParameter::Amount)
    }

    fn direction(&self) -> [f32; 2] {
        let angle = self.value(EffectParameter::Angle).to_radians();
        [angle.cos(), angle.sin()]
    }

    fn tint(&self, index: usize) -> [f32; 4] {
        let [red, green, blue] = self.colors[index];
        [red, green, blue, 1.0]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Pass {
    mode: [f32; 4],
    first: [f32; 4],
    second: [f32; 4],
    tint: [f32; 4],
    other_tint: [f32; 4],
    place: [f32; 4],
    turn: [f32; 4],
    size: [f32; 4],
}

impl Pass {
    pub(crate) fn finish(blend: BlendMode, opacity: f32) -> Self {
        let mode = match blend {
            BlendMode::Normal => 0.0,
            BlendMode::Multiply => 1.0,
            BlendMode::Screen => 2.0,
            BlendMode::Overlay => 3.0,
            BlendMode::SoftLight => 4.0,
            BlendMode::Add => 5.0,
            BlendMode::Darken => 6.0,
            BlendMode::Lighten => 7.0,
            BlendMode::Difference => 8.0,
        };
        Self {
            first: [mode, opacity, 0.0, 0.0],
            ..Self::zeroed()
        }
    }

    pub(crate) fn between(kind: TransitionKind, progress: f32, canvas: [f32; 2]) -> Self {
        let (mode, toward) = match kind {
            TransitionKind::Dissolve => (0.0, [0.0, 0.0]),
            TransitionKind::FadeThroughBlack => (1.0, [0.0, 0.0]),
            TransitionKind::SlideLeft => (2.0, [-1.0, 0.0]),
            TransitionKind::SlideRight => (2.0, [1.0, 0.0]),
            TransitionKind::SlideUp => (2.0, [0.0, -1.0]),
            TransitionKind::SlideDown => (2.0, [0.0, 1.0]),
            TransitionKind::CoverLeft => (3.0, [-1.0, 0.0]),
            TransitionKind::CoverRight => (3.0, [1.0, 0.0]),
            TransitionKind::CoverUp => (3.0, [0.0, -1.0]),
            TransitionKind::CoverDown => (3.0, [0.0, 1.0]),
            TransitionKind::WipeLeft => (4.0, [-1.0, 0.0]),
            TransitionKind::WipeRight => (4.0, [1.0, 0.0]),
            TransitionKind::WipeUp => (4.0, [0.0, -1.0]),
            TransitionKind::WipeDown => (4.0, [0.0, 1.0]),
            TransitionKind::Iris => (5.0, [0.0, 0.0]),
            TransitionKind::Zoom => (6.0, [0.0, 0.0]),
            TransitionKind::Spin => (7.0, [0.0, 0.0]),
            TransitionKind::WhipPan => (8.0, [0.0, 0.0]),
            TransitionKind::Glitch => (9.0, [0.0, 0.0]),
            TransitionKind::FlashWhite => (10.0, [0.0, 0.0]),
            TransitionKind::DissolveBlur => (11.0, [0.0, 0.0]),
            TransitionKind::DissolveLight => (12.0, [0.0, 0.0]),
        };
        Self {
            first: [mode, progress, toward[0], toward[1]],
            size: [canvas[0], canvas[1], canvas[0].min(canvas[1]), 0.0],
            ..Self::zeroed()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Full(usize),
    Small { level: usize, side: usize },
    Curves(u64),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum StepData {
    Effect(Pass),
    Grade(GradePass),
}

impl StepData {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Effect(data) => bytemuck::bytes_of(data),
            Self::Grade(data) => bytemuck::bytes_of(data),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub(crate) from: Spot,
    pub(crate) soft: Spot,
    pub(crate) to: Spot,
    pub(crate) data: StepData,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub(crate) center: [f32; 2],
    pub(crate) half: [f32; 2],
    pub(crate) angle: f32,
    pub(crate) radius: f32,
}

impl Frame {
    fn whole(canvas: [f32; 2]) -> Self {
        let half = canvas.map(|side| side / 2.0);
        Self {
            center: half,
            half,
            angle: 0.0,
            radius: 0.0,
        }
    }

    fn within(self, canvas: [f32; 2]) -> Self {
        if self.angle.abs() > 0.001 {
            return self;
        }
        let side = |index: usize| {
            let start = (self.center[index] - self.half[index]).max(0.0);
            let end = (self.center[index] + self.half[index]).min(canvas[index]);
            let half = ((end - start) / 2.0).max(0.0);
            (f32::midpoint(start, end), half)
        };
        let (across, down) = (side(0), side(1));
        Self {
            center: [across.0, down.0],
            half: [across.1, down.1],
            ..self
        }
    }

    fn cropped(self, [left, right, top, bottom]: [f32; 4]) -> Self {
        let whole = self.half.map(|half| half * 2.0);
        let moved = [
            (left - right) * whole[0] / 2.0,
            (top - bottom) * whole[1] / 2.0,
        ];
        let (sin, cos) = self.angle.sin_cos();
        Self {
            center: [
                self.center[0] + moved[0] * cos - moved[1] * sin,
                self.center[1] + moved[0] * sin + moved[1] * cos,
            ],
            half: [
                (self.half[0] * (1.0 - left - right)).max(0.0),
                (self.half[1] * (1.0 - top - bottom)).max(0.0),
            ],
            ..self
        }
    }
}

const COPY: f32 = 0.0;
const GAUSSIAN: f32 = 1.0;
const DIRECTIONAL: f32 = 2.0;
const APPROACHING: f32 = 3.0;
const SHARPENED: f32 = 4.0;
const BRIGHT_PARTS: f32 = 5.0;
const GLOWING: f32 = 6.0;
const VIGNETTED: f32 = 7.0;
const GRAINY: f32 = 8.0;
const ABERRATED: f32 = 9.0;
const BROKEN: f32 = 10.0;
const MIRRORED: f32 = 11.0;
const TILED: f32 = 12.0;
const CUT_OUT: f32 = 13.0;
const BORDERED: f32 = 14.0;
const SHADOWED: f32 = 15.0;
const MOVED: f32 = 16.0;
const LEAKING: f32 = 17.0;
const FLASHED: f32 = 18.0;
const TONED: f32 = 19.0;
const FILLED: f32 = 20.0;
const OUTLINED: f32 = 21.0;
const EDGE_REACH: f32 = 2.0;
const EDGE_LEVEL: f32 = 0.022_75;
const EDGE_SLOPE: f32 = 0.054;

pub(crate) struct Plan {
    canvas: [f32; 2],
    unit: f32,
    frame: Frame,
    current: usize,
    pub(crate) steps: Vec<Step>,
}

impl Plan {
    pub(crate) fn new(effects: &[ActiveEffect], frame: Frame, canvas: [f32; 2]) -> Self {
        let mut plan = Self {
            canvas,
            unit: canvas[0].min(canvas[1]),
            frame: frame.within(canvas),
            current: 0,
            steps: Vec::new(),
        };
        for effect in effects {
            match effect {
                ActiveEffect::Drawn(effect) => plan.add(effect),
                ActiveEffect::Graded(step) => plan.grade(step, frame),
            }
        }
        plan
    }

    pub(crate) const fn result(&self) -> Spot {
        Spot::Full(self.current)
    }

    fn data(&self, mode: f32, first: [f32; 4]) -> Pass {
        let (sin, cos) = self.frame.angle.sin_cos();
        let Frame {
            center,
            half,
            radius,
            ..
        } = self.frame;
        Pass {
            mode: [mode, 0.0, 0.0, 0.0],
            first,
            second: [0.0; 4],
            tint: [0.0; 4],
            other_tint: [0.0; 4],
            place: [center[0], center[1], half[0], half[1]],
            turn: [cos, sin, radius.min(half[0]).min(half[1]), 0.0],
            size: [self.canvas[0], self.canvas[1], self.unit, 0.0],
        }
    }

    fn put(&mut self, data: Pass, soft: Option<Spot>) {
        let from = self.result();
        self.current = 1 - self.current;
        self.steps.push(Step {
            from,
            soft: soft.unwrap_or(from),
            to: self.result(),
            data: StepData::Effect(data),
        });
    }

    fn grade(&mut self, step: &ActiveStep, frame: Frame) {
        if !step.is_seen() {
            return;
        }
        let from = self.result();
        self.current = 1 - self.current;
        self.steps.push(Step {
            from,
            soft: step.curves().map_or(from, Spot::Curves),
            to: self.result(),
            data: StepData::Grade(step.pass(frame, self.canvas)),
        });
    }

    fn apply(&mut self, mode: f32, first: [f32; 4]) {
        self.put(self.data(mode, first), None);
    }

    fn paint(&mut self, mode: f32, first: [f32; 4], effect: &DrawnEffect) {
        let data = Pass {
            tint: effect.tint(0),
            other_tint: effect.tint(1),
            ..self.data(mode, first)
        };
        self.put(data, None);
    }

    fn step(&mut self, from: Spot, to: Spot, data: Pass) {
        self.steps.push(Step {
            from,
            soft: from,
            to,
            data: StepData::Effect(data),
        });
    }

    fn smear(&self, axis: usize, scale: f32, sigma: f32) -> Pass {
        let mut step = [0.0; 4];
        step[axis] = scale / self.canvas[axis];
        step[2] = sigma.max(0.05);
        self.data(GAUSSIAN, step)
    }

    fn blurred_small(&mut self, sigma: f32, first: Pass) -> Spot {
        let mut level = 1;
        let mut scale = 2.0;
        while sigma / scale > WIDEST_KERNEL && level < LEVELS {
            level += 1;
            scale *= 2.0;
        }
        let place = |level, side| Spot::Small { level, side };
        self.step(self.result(), place(1, 0), first);
        for next in 2..=level {
            let copy = self.data(COPY, [0.0; 4]);
            self.step(place(next - 1, 0), place(next, 0), copy);
        }
        let across = self.smear(0, scale, sigma / scale);
        let down = self.smear(1, scale, sigma / scale);
        self.step(place(level, 0), place(level, 1), across);
        self.step(place(level, 1), place(level, 0), down);
        place(level, 0)
    }

    fn blur(&mut self, sigma: f32) {
        if sigma < UNSEEN_BLUR {
            return;
        }
        if sigma <= SHARP_BLUR {
            let (across, down) = (self.smear(0, 1.0, sigma), self.smear(1, 1.0, sigma));
            self.put(across, None);
            self.put(down, None);
            return;
        }
        let copy = self.data(COPY, [0.0; 4]);
        let small = self.blurred_small(sigma, copy);
        self.current = 1 - self.current;
        self.step(small, self.result(), copy);
    }

    fn sigma(&self, share: f32) -> f32 {
        share * LARGEST_BLUR * self.unit
    }

    fn add(&mut self, effect: &DrawnEffect) {
        use EffectParameter as P;
        let amount = effect.amount();
        match effect.kind {
            EffectKind::BackgroundFill => self.fill(effect),
            EffectKind::GaussianBlur => self.blur(self.sigma(amount)),
            EffectKind::DirectionalBlur => {
                let length = amount * 0.25 * self.unit / (SAMPLES * SAMPLES);
                let [x, y] = effect.direction();
                for step in [length, length * SAMPLES] {
                    let step = [x * step / self.canvas[0], y * step / self.canvas[1]];
                    self.apply(DIRECTIONAL, [step[0], step[1], 0.0, 0.0]);
                }
            }
            EffectKind::ZoomBlur => {
                let strength = (1.0 + amount * 0.5).ln() / (SAMPLES * SAMPLES);
                let center = [effect.share(P::X), effect.share(P::Y)];
                for step in [strength, strength * SAMPLES] {
                    self.apply(APPROACHING, [center[0], center[1], step, 0.0]);
                }
            }
            EffectKind::Sharpen => self.apply(SHARPENED, [amount * 3.0, 0.0, 0.0, 0.0]),
            EffectKind::Glow => {
                let bright = self.data(BRIGHT_PARTS, [effect.share(P::Threshold), 0.0, 0.0, 0.0]);
                let sigma = self.sigma(effect.share(P::Size)).max(1.0);
                let soft = self.blurred_small(sigma, bright);
                let data = self.data(GLOWING, [amount * 1.5, 0.0, 0.0, 0.0]);
                self.put(data, Some(soft));
            }
            EffectKind::Vignette => {
                let inner = 0.2 + effect.share(P::Size) * 0.8;
                let softness = 0.01 + effect.share(P::Softness) * 0.5;
                self.apply(VIGNETTED, [amount, inner, softness, 0.0]);
            }
            EffectKind::Grain => {
                let size = 1.0 + effect.share(P::Size) * 6.0;
                let size = (size * self.unit / 1080.0).max(1.0);
                let moment = (effect.seconds * GRAINS_PER_SECOND).floor();
                self.apply(GRAINY, [amount * 0.4, size, moment, 0.0]);
            }
            EffectKind::ChromaticAberration => {
                self.apply(ABERRATED, [amount * 0.04, 0.0, 0.0, 0.0]);
            }
            EffectKind::Glitch => {
                let rate = 4.0 + effect.share(P::Speed) * 16.0;
                let moment = (effect.seconds * rate).floor();
                self.apply(BROKEN, [amount, moment, 0.0, 0.0]);
            }
            EffectKind::Mirror => {
                let [x, y] = effect.direction();
                let reach = x.abs() * self.frame.half[0] + y.abs() * self.frame.half[1];
                let line = (effect.share(P::Position) * 2.0 - 1.0) * reach;
                self.apply(MIRRORED, [x, y, line, 0.0]);
            }
            EffectKind::Tile => self.apply(TILED, [effect.value(P::Count), 0.0, 0.0, 0.0]),
            _ => self.decorate(effect),
        }
    }

    fn decorate(&mut self, effect: &DrawnEffect) {
        use EffectParameter as P;
        let amount = effect.amount();
        match effect.kind {
            EffectKind::Crop => {
                let sides = [P::Left, P::Right, P::Top, P::Bottom];
                self.frame = self.frame.cropped(sides.map(|side| effect.share(side)));
                self.frame.radius = 0.0;
                let feather = effect.share(P::Softness) * 0.25 * self.unit;
                self.apply(CUT_OUT, [feather, 0.0, 0.0, 0.0]);
            }
            EffectKind::RoundedCorners => {
                let short = self.frame.half[0].min(self.frame.half[1]);
                self.frame.radius = effect.share(P::Size) * short;
                self.apply(CUT_OUT, [0.0; 4]);
            }
            EffectKind::Border => {
                let width = effect.share(P::Size) * 0.1 * self.unit;
                if width > 0.0 {
                    self.paint(BORDERED, [width, 0.0, 0.0, 0.0], effect);
                }
            }
            EffectKind::DropShadow => {
                let sigma = self.sigma(effect.share(P::Softness));
                let copy = self.data(COPY, [0.0; 4]);
                let soft = self.blurred_small(sigma, copy);
                let distance = effect.share(P::Distance) * 0.2 * self.unit;
                let [x, y] = effect.direction();
                let first = [
                    x * distance / self.canvas[0],
                    y * distance / self.canvas[1],
                    effect.share(P::Opacity),
                    0.0,
                ];
                let data = Pass {
                    tint: effect.tint(0),
                    ..self.data(SHADOWED, first)
                };
                self.put(data, Some(soft));
            }
            EffectKind::Outline => self.outline(effect),
            EffectKind::Shake => self.shake(effect),
            EffectKind::LightLeak => {
                let time = effect.seconds * (0.2 + effect.share(P::Speed) * 2.0);
                self.paint(LEAKING, [amount, time, 0.0, 0.0], effect);
            }
            EffectKind::Flash => self.paint(FLASHED, [amount, 0.0, 0.0, 0.0], effect),
            EffectKind::Duotone => self.paint(TONED, [amount, 0.0, 0.0, 0.0], effect),
            _ => {}
        }
    }

    fn outline(&mut self, effect: &DrawnEffect) {
        let width = effect.share(EffectParameter::Size) * 0.1 * self.unit;
        if width < 0.5 {
            return;
        }
        let sigma = width / EDGE_REACH;
        let copy = self.data(COPY, [0.0; 4]);
        let soft = self.blurred_small(sigma, copy);
        let data = Pass {
            tint: effect.tint(0),
            ..self.data(OUTLINED, [EDGE_LEVEL, sigma / EDGE_SLOPE, 0.0, 0.0])
        };
        self.put(data, Some(soft));
    }

    fn shake(&mut self, effect: &DrawnEffect) {
        let reach = effect.amount() * 0.05;
        let pace = (0.7 + effect.share(EffectParameter::Speed) * 5.0) * effect.seconds * TAU;
        let wave = |phase: f32| {
            let waves = [(1.0, 0.55), (1.73, 0.3), (2.91, 0.15)];
            let parts = waves.map(|(speed, height)| (pace * speed + phase).sin() * height);
            parts.iter().sum::<f32>()
        };
        let moved = [wave(0.0), wave(2.1)].map(|value| value * reach * self.unit);
        let turn = wave(4.4) * reach * 0.25;
        let long = self.canvas[0].max(self.canvas[1]) / self.unit;
        let zoom = 1.0 + 2.0 * reach + reach * 0.5 * long;
        self.apply(MOVED, [moved[0], moved[1], turn, zoom]);
        let (sin, cos) = turn.sin_cos();
        let middle = self.canvas.map(|side| side / 2.0);
        let away = [
            (self.frame.center[0] - middle[0]) * zoom,
            (self.frame.center[1] - middle[1]) * zoom,
        ];
        self.frame = Frame {
            center: [
                middle[0] + away[0] * cos - away[1] * sin + moved[0],
                middle[1] + away[0] * sin + away[1] * cos + moved[1],
            ],
            half: self.frame.half.map(|half| half * zoom),
            angle: self.frame.angle + turn,
            radius: self.frame.radius * zoom,
        }
        .within(self.canvas);
    }

    fn fill(&mut self, effect: &DrawnEffect) {
        let half = self.frame.half.map(|half| half.max(1.0));
        let (sin, cos) = self.frame.angle.sin_cos();
        let longer = (half[0] / half[1]).max(half[1] / half[0]);
        let ratios = [
            self.canvas[0] / (2.0 * half[0]),
            self.canvas[1] / (2.0 * half[1]),
        ];
        let scale = ratios[0].max(ratios[1]) * (cos.abs() + sin.abs() * longer);
        let copy = self.data(COPY, [0.0; 4]);
        let soft = self.blurred_small(self.sigma(effect.amount()) / scale, copy);
        let light = 1.0 - effect.share(EffectParameter::Shade);
        let data = self.data(FILLED, [scale, light, 0.0, 0.0]);
        self.put(data, Some(soft));
        self.frame = Frame::whole(self.canvas);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::Animated;

    const CANVAS: [f32; 2] = [1080.0, 1920.0];

    fn effect(kind: EffectKind, values: &[(EffectParameter, f32)]) -> ActiveEffect {
        let mut effect = Effect::new(kind);
        for (parameter, value) in values {
            effect.values.insert(*parameter, Animated::Fixed(*value));
        }
        ActiveEffect::at(&effect, TimeCode::from_millis(700))
    }

    fn plan(effects: &[ActiveEffect]) -> Plan {
        Plan::new(effects, Frame::whole(CANVAS), CANVAS)
    }

    #[test]
    fn no_step_reads_the_picture_it_writes() {
        let every = [
            EffectKind::GaussianBlur,
            EffectKind::Glow,
            EffectKind::DropShadow,
            EffectKind::Outline,
            EffectKind::BackgroundFill,
            EffectKind::ZoomBlur,
        ];
        let effects: Vec<_> = every.iter().map(|kind| effect(*kind, &[])).collect();
        let plan = plan(&effects);
        assert!(plan.steps.len() > every.len());
        for step in &plan.steps {
            assert!(step.to != step.from && step.to != step.soft, "{step:?}");
        }
        assert_eq!(plan.steps.last().unwrap().to, plan.result());
    }

    #[test]
    fn a_blur_of_nothing_costs_nothing_and_a_big_one_is_done_small() {
        let blur = |amount| {
            let effect = effect(
                EffectKind::GaussianBlur,
                &[(EffectParameter::Amount, amount)],
            );
            plan(&[effect]).steps
        };
        assert_eq!(blur(0.0).len(), 0);
        assert_eq!(blur(3.0).len(), 2);
        let small = |step: &Step| matches!(step.to, Spot::Small { level: 4, .. });
        assert!(blur(100.0).iter().any(small));
    }

    #[test]
    fn corners_and_borders_follow_the_crop() {
        let crop = effect(EffectKind::Crop, &[(EffectParameter::Left, 50.0)]);
        let round = effect(
            EffectKind::RoundedCorners,
            &[(EffectParameter::Size, 100.0)],
        );
        let plan = plan(&[crop, round]);
        assert!((plan.frame.center[0] - 810.0).abs() < 0.01);
        assert!((plan.frame.half[0] - 270.0).abs() < 0.01);
        assert!((plan.frame.radius - 270.0).abs() < 0.01);
    }
}
