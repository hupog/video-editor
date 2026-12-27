#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Animated, BlendMode, ClipId, ColorAdjust, ColorStep, Cube, Effect, EffectKind, EffectParameter,
    Fit, KeyScreen, TimeCode,
};
use render::{
    ActiveEffect, Compositor, Drawing, Grading, Master, MasterKind, Matrix, Pixels, Planes,
    SampleDepth, TextImage, TransferCurve, headless_gpu,
};
use std::sync::Arc;
use video_surface::GpuHandle;

const SIDE: usize = 64;
const SIZE: (u32, u32) = (64, 64);
const BLACK: u16 = 64;
const HLG_WHITE: u16 = 721;
const PQ_WHITE: u16 = 573;
const PQ_THOUSAND: u16 = 723;

struct Shot {
    planes: [Vec<u8>; 3],
    transfer: TransferCurve,
}

impl Shot {
    fn new(transfer: TransferCurve, levels: [u16; 3]) -> Self {
        let counts = [SIDE * SIDE, SIDE * SIDE / 4, SIDE * SIDE / 4];
        let fill = |index: usize| levels[index].to_le_bytes().repeat(counts[index]);
        Self {
            planes: [0, 1, 2].map(fill),
            transfer,
        }
    }

    fn gray(transfer: TransferCurve, level: u16) -> Self {
        Self::new(transfer, [level, 512, 512])
    }

    fn drawing(&self) -> Drawing<'_> {
        let is_sdr = self.transfer == TransferCurve::Sdr;
        Drawing {
            clip: ClipId::generate(),
            pixels: Pixels::Video(Planes {
                size: SIZE,
                data: [&self.planes[0], &self.planes[1], &self.planes[2]],
                strides: [SIDE * 2, SIDE, SIDE],
                alpha: None,
                depth: SampleDepth::Ten,
                matrix: if is_sdr {
                    Matrix::Bt709
                } else {
                    Matrix::Bt2020
                },
                transfer: self.transfer,
                full_range: false,
                rotation_degrees: 0,
                version: 0,
                steady: None,
            }),
            fit: Fit::Contain,
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
            color: ColorAdjust::default(),
            grading: None,
            mask: None,
            effects: &[],
            blend: BlendMode::Normal,
        }
    }
}

struct Screen {
    compositor: Compositor,
    master: Master,
}

impl Screen {
    fn on(gpu: GpuHandle, kind: MasterKind) -> Self {
        Self {
            compositor: Compositor::in_hdr(gpu.clone(), SIZE),
            master: Master::new(gpu, SIZE, kind).unwrap(),
        }
    }

    fn new(kind: MasterKind) -> Self {
        Self::on(headless_gpu().unwrap(), kind)
    }

    fn shows(&mut self, drawings: &[Drawing<'_>]) -> [u16; 3] {
        self.compositor.compose(drawings);
        let shown = self.master.read(self.compositor.composed()).unwrap();
        let [light, blue, red, _] = shown.pixels[SIDE * SIDE / 2 + SIDE / 2];
        [light, blue, red]
    }

    fn light(&mut self, drawing: Drawing<'_>) -> u16 {
        self.shows(&[drawing])[0]
    }
}

fn near(actual: [u16; 3], expected: [u16; 3], limit: u16) -> bool {
    let mut pairs = actual.iter().zip(expected);
    pairs.all(|(a, b)| a.abs_diff(b) <= limit)
}

fn nits(level: u16) -> f64 {
    let signal = (f64::from(level) - 64.0) / 876.0;
    let power = signal.powf(1.0 / 78.843_75);
    let ratio = (power - 0.835_937_5).max(0.0) / (18.851_562_5 - 18.687_5 * power);
    10_000.0 * ratio.powf(1.0 / 0.159_301_757_812_5)
}

fn is_about(level: u16, expected: f64) -> bool {
    (nits(level) / expected - 1.0).abs() < 0.04
}

fn graded(step: &ColorStep) -> [ActiveEffect; 1] {
    [ActiveEffect::graded(step, TimeCode::ZERO, None)]
}

fn effect(kind: EffectKind, values: &[(EffectParameter, f32)]) -> [ActiveEffect; 1] {
    let mut effect = Effect::new(kind);
    for (parameter, value) in values {
        effect.values.insert(*parameter, Animated::Fixed(*value));
    }
    [ActiveEffect::at(&effect, TimeCode::ZERO)]
}

fn white_title() -> TextImage {
    TextImage {
        width: 64,
        height: 64,
        pixels: Arc::new(vec![255; SIDE * SIDE * 4]),
        center_x: 32,
        center_y: 32,
    }
}

#[test]
fn hdr_recordings_come_out_with_the_levels_they_went_in_with() {
    for (kind, curve, top) in [
        (MasterKind::Hlg, TransferCurve::Hlg, 940),
        (MasterKind::Pq, TransferCurve::Pq, PQ_THOUSAND - 1),
    ] {
        let mut screen = Screen::new(kind);
        for level in (BLACK..=top).step_by(23) {
            let shown = screen.shows(&[Shot::gray(curve, level).drawing()]);
            assert!(
                near(shown, [level, 512, 512], 2),
                "{kind:?} {level}: {shown:?}"
            );
        }
        for color in [[400, 480, 700], [450, 600, 420], [450, 400, 460]] {
            let shown = screen.shows(&[Shot::new(curve, color).drawing()]);
            assert!(near(shown, color, 3), "{kind:?} {color:?}: {shown:?}");
        }
    }
}

#[test]
fn hlg_and_pq_agree_on_the_light_and_nothing_passes_a_thousand_nits() {
    let mut screen = Screen::new(MasterKind::Pq);
    let hlg = |level| Shot::gray(TransferCurve::Hlg, level);
    assert!(is_about(screen.light(hlg(HLG_WHITE).drawing()), 203.0));
    assert!(is_about(screen.light(hlg(940).drawing()), 1000.0));
    let bright = Shot::gray(TransferCurve::Pq, 900);
    assert!(screen.light(bright.drawing()).abs_diff(PQ_THOUSAND) <= 1);
    let mut screen = Screen::new(MasterKind::Hlg);
    assert!(screen.light(bright.drawing()).abs_diff(940) <= 1);
}

#[test]
fn normal_video_and_titles_are_at_the_reference_white() {
    let title = white_title();
    for (kind, white) in [(MasterKind::Hlg, HLG_WHITE), (MasterKind::Pq, PQ_WHITE)] {
        let mut screen = Screen::new(kind);
        let shot = Shot::gray(TransferCurve::Sdr, 940);
        let written = Drawing {
            pixels: Pixels::Text(&title),
            ..shot.drawing()
        };
        for drawing in [shot.drawing(), written] {
            let shown = screen.shows(&[drawing]);
            assert!(near(shown, [white, 512, 512], 1), "{kind:?}: {shown:?}");
        }
        let black = Shot::gray(TransferCurve::Sdr, BLACK);
        assert!(near(screen.shows(&[black.drawing()]), [BLACK, 512, 512], 1));
    }
}

#[test]
fn normal_video_with_changes_has_the_same_light_as_in_a_normal_file() {
    let gpu = headless_gpu().unwrap();
    let mut normal = Compositor::new(gpu.clone(), SIZE);
    let plain = Master::new(gpu.clone(), SIZE, MasterKind::TenBitSignal).unwrap();
    let mut screen = Screen::on(gpu, MasterKind::Pq);
    let step = ColorStep {
        contrast: 1.2,
        midtone_tint: [0.05; 3],
        ..ColorStep::default()
    };
    let effects = graded(&step);
    for level in (400..900).step_by(100) {
        let shot = Shot::gray(TransferCurve::Sdr, level);
        let drawing = Drawing {
            effects: &effects,
            ..shot.drawing()
        };
        normal.compose(&[drawing]);
        let shown = plain.read(normal.composed()).unwrap().pixels[SIDE][0];
        let signal = (f64::from(shown) - 64.0) / 876.0;
        let expected = 203.0 * ((signal + 0.055) / 1.055).powf(2.4);
        let light = screen.light(drawing);
        assert!(
            is_about(light, expected),
            "{level}: {} {expected}",
            nits(light)
        );
    }
}

#[test]
fn a_camera_recording_keeps_light_above_white() {
    let mut screen = Screen::new(MasterKind::Pq);
    let camera = |level| Shot::gray(TransferCurve::SLog3, level);
    let gray = camera(420);
    let gray = Drawing { ..gray.drawing() };
    assert!(is_about(screen.light(gray), 0.18 * 203.0));
    let [bright, brighter] = [700, 850].map(|level| nits(screen.light(camera(level).drawing())));
    assert!(
        bright > 400.0 && brighter > bright && brighter < 1000.0,
        "{bright} {brighter}"
    );
}

#[test]
fn changes_keep_the_light_above_white() {
    let mut screen = Screen::new(MasterKind::Pq);
    let shot = Shot::gray(TransferCurve::Hlg, 940);
    let mut lit = |step: ColorStep| {
        let effects = graded(&step);
        screen.light(Drawing {
            effects: &effects,
            ..shot.drawing()
        })
    };
    let darker = lit(ColorStep {
        exposure: -1.0,
        ..ColorStep::default()
    });
    assert!(is_about(darker, 500.0), "{}", nits(darker));
    let recolored = lit(ColorStep {
        saturation: 0.5,
        ..ColorStep::default()
    });
    assert!(is_about(recolored, 1000.0), "{}", nits(recolored));
    let same = Cube {
        size: 2,
        colors: [0.0, 1.0]
            .into_iter()
            .flat_map(|blue| {
                [0.0, 1.0]
                    .into_iter()
                    .flat_map(move |green| [0.0, 1.0].map(|red| [red, green, blue]))
            })
            .collect(),
    };
    let grading = Some(Grading {
        name: "same",
        cube: &same,
        strength: 1.0,
    });
    let looked = screen.light(Drawing {
        grading,
        ..shot.drawing()
    });
    assert!(is_about(looked, 1000.0), "{}", nits(looked));
    let half = Drawing {
        opacity: 0.5,
        ..shot.drawing()
    };
    assert!(is_about(screen.light(half), 500.0));
}

#[test]
fn color_outside_a_normal_screen_disappears_only_when_it_is_asked() {
    let mut screen = Screen::new(MasterKind::Hlg);
    let red = [400, 440, 800];
    let shot = Shot::new(TransferCurve::Hlg, red);
    let mut with = |saturation: f32| {
        let step = ColorStep {
            saturation,
            exposure: 0.0001,
            ..ColorStep::default()
        };
        let effects = graded(&step);
        screen.shows(&[Drawing {
            effects: &effects,
            ..shot.drawing()
        }])
    };
    assert!(near(with(0.9999), red, 4), "{:?}", with(0.9999));
    let gray = with(0.0);
    assert!(
        near([gray[0], gray[1], gray[2]], [gray[0], 512, 512], 2),
        "{gray:?}"
    );
}

#[test]
fn blending_never_darkens_a_highlight_below_white_by_mistake() {
    let mut screen = Screen::new(MasterKind::Pq);
    let bright = Shot::gray(TransferCurve::Hlg, 940);
    let [black, white] = [BLACK, 940].map(|level| Shot::gray(TransferCurve::Sdr, level));
    let mut light = |below: &Shot, above: &Shot, blend| {
        let above = Drawing {
            blend,
            ..above.drawing()
        };
        nits(screen.shows(&[below.drawing(), above])[0])
    };
    let mut check = |below, above, blend, expected: f64| {
        let shown = light(below, above, blend);
        let limit = (expected * 0.04).max(1.0);
        assert!(
            (shown - expected).abs() <= limit,
            "{blend:?}: {shown} {expected}"
        );
    };
    check(&bright, &white, BlendMode::Multiply, 1000.0);
    check(&bright, &black, BlendMode::Multiply, 0.0);
    check(&bright, &white, BlendMode::Darken, 203.0);
    check(&bright, &bright, BlendMode::Difference, 0.0);
    for blend in [
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::Add,
        BlendMode::Lighten,
        BlendMode::Difference,
    ] {
        check(&bright, &black, blend, 1000.0);
    }
    check(&black, &bright, BlendMode::Screen, 1000.0);
}

#[test]
fn a_nested_clip_with_a_color_screen_keeps_its_highlights() {
    let mut screen = Screen::new(MasterKind::Pq);
    let bright = Shot::gray(TransferCurve::Hlg, 940);
    let clip = ClipId::generate();
    screen.compositor.compose_nested(clip, &[bright.drawing()]);
    let color = ColorAdjust {
        key: KeyScreen::Green,
        key_strength: 0.5,
        ..ColorAdjust::default()
    };
    let nested = Drawing {
        clip,
        pixels: Pixels::Nested,
        color,
        ..bright.drawing()
    };
    assert!(is_about(screen.light(nested), 1000.0));
}

fn interface_gpu() -> GpuHandle {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let options = wgpu::RequestAdapterOptions::default();
    let adapter = pollster::block_on(instance.request_adapter(&options)).unwrap();
    let descriptor = wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits {
            max_bind_groups: 2,
            max_non_sampler_bindings: 2048,
            ..wgpu::Limits::default()
        },
        ..wgpu::DeviceDescriptor::default()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).unwrap();
    GpuHandle { device, queue }
}

#[test]
fn effects_keep_the_light_above_white_on_the_limited_device() {
    let mut screen = Screen::on(interface_gpu(), MasterKind::Pq);
    let shot = Shot::gray(TransferCurve::Hlg, 940);
    for kind in [
        EffectKind::GaussianBlur,
        EffectKind::DirectionalBlur,
        EffectKind::ZoomBlur,
        EffectKind::Sharpen,
        EffectKind::Glow,
        EffectKind::ChromaticAberration,
        EffectKind::Mirror,
        EffectKind::Tile,
        EffectKind::RoundedCorners,
        EffectKind::DropShadow,
    ] {
        let effects = effect(kind, &[]);
        let shown = nits(screen.light(Drawing {
            effects: &effects,
            ..shot.drawing()
        }));
        assert!(shown > 900.0, "{kind:?}: {shown}");
    }
    let effects = effect(EffectKind::Grain, &[(EffectParameter::Amount, 5.0)]);
    let grainy = nits(screen.light(Drawing {
        effects: &effects,
        ..shot.drawing()
    }));
    assert!(grainy > 700.0, "{grainy}");
    let step = ColorStep {
        saturation: 0.5,
        ..ColorStep::default()
    };
    let effects = graded(&step);
    let stepped = Drawing {
        effects: &effects,
        ..shot.drawing()
    };
    assert!(is_about(screen.light(stepped), 1000.0));
}
