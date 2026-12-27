use crate::effects::Frame;
use crate::scene::MaskArea;
use bytemuck::{Pod, Zeroable};
use domain::{ColorCurves, ColorStep, ColorStepId, MaskShape, Steadied, TimeCode, Tone};
use half::f16;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) const TABLE_SIZE: (u32, u32) = (256, 2);

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveStep {
    step: ColorStep,
    mask: Option<MaskArea>,
    curves: Option<u64>,
    reveals: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GradePass {
    basic: [f32; 4],
    more: [f32; 4],
    shadow_tint: [f32; 4],
    midtone_tint: [f32; 4],
    highlight_tint: [f32; 4],
    tone: [f32; 4],
    tone_ranges: [f32; 4],
    tone_soft: [f32; 4],
    mask_place: [f32; 4],
    mask_look: [f32; 4],
    place: [f32; 4],
    turn: [f32; 4],
    size: [f32; 4],
}

fn mark(curves: &ColorCurves) -> Option<u64> {
    if curves.is_flat() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    for line in curves.tones().into_iter().chain(curves.changes()) {
        line.len().hash(&mut hasher);
        for value in line.iter().flatten() {
            value.to_bits().hash(&mut hasher);
        }
    }
    Some(hasher.finish())
}

const fn with([red, green, blue]: [f32; 3], last: bool) -> [f32; 4] {
    [red, green, blue, if last { 1.0 } else { 0.0 }]
}

impl ActiveStep {
    pub(crate) fn at(step: &ColorStep, elapsed: TimeCode, steadied: Option<Steadied>) -> Self {
        Self {
            mask: step
                .mask
                .as_ref()
                .map(|mask| MaskArea::at(mask, elapsed, steadied)),
            curves: mark(&step.curves),
            step: step.clone(),
            reveals: false,
        }
    }

    pub(crate) fn is_seen(&self) -> bool {
        self.reveals || !self.step.is_neutral()
    }

    pub(crate) fn reveal(&mut self, wanted: ColorStepId) -> bool {
        self.reveals = self.step.id == wanted;
        self.reveals
    }

    pub(crate) const fn curves(&self) -> Option<u64> {
        self.curves
    }

    #[expect(clippy::cast_precision_loss, reason = "a table has few places")]
    pub(crate) fn table(&self) -> Vec<u8> {
        let curves = &self.step.curves;
        let last = (TABLE_SIZE.0 - 1) as f32;
        let places = || (0..TABLE_SIZE.0).map(|place| place as f32 / last);
        let tones = places().flat_map(|x| curves.tones().map(|line| ColorCurves::level(line, x)));
        let changes = places().flat_map(|x| {
            let [hue, saturation, light, by_saturation] = curves.changes();
            let [hue, saturation, light] =
                [hue, saturation, light].map(|line| ColorCurves::around(line, x));
            [
                hue,
                saturation,
                light,
                ColorCurves::change(by_saturation, x),
            ]
        });
        let every = tones.chain(changes);
        every
            .flat_map(|value| f16::from_f32(value).to_ne_bytes())
            .collect()
    }

    #[expect(
        clippy::float_cmp,
        reason = "an untouched value is exactly the starting one"
    )]
    pub(crate) fn pass(&self, frame: Frame, canvas: [f32; 2]) -> GradePass {
        let step = &self.step;
        let tints = [step.shadow_tint, step.midtone_tint, step.highlight_tint];
        let is_recolored =
            self.curves.is_some() || step.saturation != 1.0 || tints != [[0.0; 3]; 3];
        let flag = |on: bool| f32::from(u8::from(on));
        let tone = step.tone.unwrap_or_default();
        let Tone {
            saturation: [dull, vivid],
            light: [dark, bright],
            ..
        } = tone;
        let (sin, cos) = frame.angle.sin_cos();
        GradePass {
            basic: [
                step.exposure,
                step.contrast,
                step.saturation,
                step.temperature,
            ],
            more: [step.tint, step.shadows, step.highlights, step.strength],
            shadow_tint: with(step.shadow_tint, self.curves.is_some()),
            midtone_tint: with(step.midtone_tint, is_recolored),
            highlight_tint: with(step.highlight_tint, self.reveals),
            tone: [
                flag(step.tone.is_some()),
                tone.hue / 360.0,
                tone.width / 360.0,
                flag(tone.inverted),
            ],
            tone_ranges: [dull, vivid, dark, bright],
            tone_soft: [
                (tone.softness / 6.0).max(0.001),
                (tone.softness * 0.3).max(0.001),
                0.0,
                0.0,
            ],
            mask_place: self
                .mask
                .map_or([0.0; 4], |mask| [mask.x, mask.y, mask.width, mask.height]),
            mask_look: self.mask.map_or([0.0; 4], |mask| {
                let kind = match mask.shape {
                    MaskShape::Rectangle => 1.0,
                    MaskShape::Ellipse => 2.0,
                };
                [kind, mask.feather, flag(mask.inverted), 0.0]
            }),
            place: [
                frame.center[0],
                frame.center[1],
                frame.half[0],
                frame.half[1],
            ],
            turn: [cos, sin, 0.0, 0.0],
            size: [canvas[0], canvas[1], 0.0, 0.0],
        }
    }
}
