#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Animated, BlendMode, ClipId, ColorAdjust, Effect, EffectKind, EffectParameter, Fit, TimeCode,
    TransitionKind,
};
use render::{
    ActiveEffect, Change, Compositor, Drawing, Matrix, Nv12Frame, Pixels, Planes, SampleDepth,
    TransferCurve, headless_gpu,
};
use video_surface::GpuHandle;

const CANVAS: (u32, u32) = (128, 256);
const SIDE: usize = 128;

struct Picture([Vec<u8>; 3]);

impl Picture {
    fn new(luma: impl Fn(usize, usize) -> u8) -> Self {
        let chroma = vec![128; SIDE * SIDE / 4];
        let luma = (0..SIDE * SIDE).map(|index| luma(index % SIDE, index / SIDE));
        Self([luma.collect(), chroma.clone(), chroma])
    }

    fn flat(level: u8) -> Self {
        Self::new(|_, _| level)
    }

    fn halves() -> Self {
        Self::new(|x, _| if x < SIDE / 2 { 40 } else { 200 })
    }

    fn drawing(&self) -> Drawing<'_> {
        Drawing {
            clip: ClipId::generate(),
            pixels: Pixels::Video(Planes {
                size: (128, 128),
                data: [&self.0[0], &self.0[1], &self.0[2]],
                strides: [SIDE, SIDE / 2, SIDE / 2],
                alpha: None,
                depth: SampleDepth::Eight,
                matrix: Matrix::Bt709,
                transfer: TransferCurve::Sdr,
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

fn below<'a>(picture: &'a Picture, effects: &'a [ActiveEffect]) -> Drawing<'a> {
    Drawing {
        pixels: Pixels::Below,
        effects,
        ..picture.drawing()
    }
}

fn active(kind: EffectKind, values: &[(EffectParameter, f32)], millis: i64) -> [ActiveEffect; 1] {
    let mut effect = Effect::new(kind);
    for (parameter, value) in values {
        effect.values.insert(*parameter, Animated::Fixed(*value));
    }
    [ActiveEffect::at(&effect, TimeCode::from_millis(millis))]
}

fn compositor() -> Compositor {
    Compositor::new(headless_gpu().unwrap(), CANVAS)
}

fn luma(frame: &Nv12Frame, x: usize, y: usize) -> u8 {
    frame.luma[y * frame.stride + x]
}

fn close(actual: u8, expected: u8) -> bool {
    actual.abs_diff(expected) <= 2
}

fn differs(first: &Nv12Frame, second: &Nv12Frame) -> u8 {
    let pairs = first.luma.iter().zip(&second.luma);
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

const MIDDLE: usize = 128;
const TOP: usize = 64;
const LEFT_OUT: usize = 20;

#[test]
fn an_effect_at_zero_leaves_the_picture_as_it_was() {
    let mut compositor = compositor();
    let picture = Picture::halves();
    let plain = compositor.render(&[picture.drawing()]).unwrap();
    for kind in [
        EffectKind::GaussianBlur,
        EffectKind::DirectionalBlur,
        EffectKind::ZoomBlur,
        EffectKind::Sharpen,
        EffectKind::Glow,
        EffectKind::Vignette,
        EffectKind::Grain,
        EffectKind::ChromaticAberration,
        EffectKind::Glitch,
        EffectKind::Shake,
        EffectKind::LightLeak,
        EffectKind::Flash,
        EffectKind::Duotone,
    ] {
        let effects = active(kind, &[(EffectParameter::Amount, 0.0)], 300);
        let drawing = Drawing {
            effects: &effects,
            ..picture.drawing()
        };
        let worst = differs(&plain, &compositor.render(&[drawing]).unwrap());
        assert!(worst <= 1, "{kind:?} differs by {worst}");
    }
}

#[test]
fn blurs_spread_an_edge_only_in_their_direction() {
    let mut compositor = compositor();
    let picture = Picture::halves();
    let mut shown = |kind, values: &[(EffectParameter, f32)]| {
        let effects = active(kind, values, 0);
        let drawing = Drawing {
            effects: &effects,
            fit: Fit::Cover,
            ..picture.drawing()
        };
        compositor.render(&[drawing]).unwrap()
    };
    let amount = (EffectParameter::Amount, 100.0);
    for kind in [EffectKind::GaussianBlur, EffectKind::DirectionalBlur] {
        let frame = shown(kind, &[amount]);
        let levels = [40, 58, 63, 69, 90].map(|x| luma(&frame, x, MIDDLE));
        assert!(
            levels.windows(2).all(|pair| pair[0] < pair[1]),
            "{levels:?}"
        );
        assert!(close(luma(&frame, 2, MIDDLE), 40) && close(luma(&frame, 125, MIDDLE), 200));
    }
    let along = shown(
        EffectKind::DirectionalBlur,
        &[amount, (EffectParameter::Angle, 90.0)],
    );
    assert!(close(luma(&along, 58, MIDDLE), 40) && close(luma(&along, 69, MIDDLE), 200));
    let zoom = shown(EffectKind::ZoomBlur, &[amount, (EffectParameter::X, 0.0)]);
    assert!(luma(&zoom, 70, MIDDLE) < 190 && close(luma(&zoom, 30, MIDDLE), 40));
}

#[test]
fn crop_corners_border_and_shadow_are_drawn_where_the_picture_ends() {
    let mut compositor = compositor();
    let picture = Picture::flat(150);
    let mut shown = |kind, values: &[(EffectParameter, f32)]| {
        let effects = active(kind, values, 0);
        let front = Drawing {
            effects: &effects,
            scale: 0.75,
            ..picture.drawing()
        };
        let back = Picture::flat(200);
        let back = Drawing {
            fit: Fit::Cover,
            ..back.drawing()
        };
        compositor.render(&[back, front]).unwrap()
    };
    let crop = shown(EffectKind::Crop, &[(EffectParameter::Left, 50.0)]);
    assert!(close(luma(&crop, 60, MIDDLE), 200) && close(luma(&crop, 67, MIDDLE), 150));
    let round = shown(
        EffectKind::RoundedCorners,
        &[(EffectParameter::Size, 100.0)],
    );
    assert!(close(luma(&round, 19, 83), 200) && close(luma(&round, 64, 83), 150));
    let border = shown(EffectKind::Border, &[(EffectParameter::Size, 50.0)]);
    assert!(close(luma(&border, 18, MIDDLE), 235) && close(luma(&border, 24, MIDDLE), 150));
    let shadow = shown(
        EffectKind::DropShadow,
        &[
            (EffectParameter::Angle, 0.0),
            (EffectParameter::Softness, 0.0),
            (EffectParameter::Opacity, 100.0),
            (EffectParameter::Distance, 40.0),
        ],
    );
    assert!(close(luma(&shadow, 116, MIDDLE), 16) && close(luma(&shadow, 125, MIDDLE), 200));
    assert!(close(luma(&shadow, 8, MIDDLE), 200) && close(luma(&shadow, 64, MIDDLE), 150));
}

#[test]
fn an_outline_and_a_shadow_follow_the_shape_of_a_transparent_picture() {
    let mut compositor = compositor();
    let picture = Picture::flat(100);
    let from_middle = |x: usize, y: usize| {
        let away = |place: usize| place.abs_diff(SIDE / 2).pow(2);
        away(x) + away(y)
    };
    let round = |index| u8::from(from_middle(index % SIDE, index / SIDE) < 30 * 30) * 255;
    let alpha: Vec<u8> = (0..SIDE * SIDE).map(round).collect();
    let mut shown = |kind, values: &[(EffectParameter, f32)]| {
        let effects = active(kind, values, 0);
        let mut front = Drawing {
            effects: &effects,
            ..picture.drawing()
        };
        if let Pixels::Video(planes) = &mut front.pixels {
            planes.alpha = Some((&alpha, SIDE));
        }
        let back = Picture::flat(60);
        let back = Drawing {
            fit: Fit::Cover,
            ..back.drawing()
        };
        compositor.render(&[back, front]).unwrap()
    };
    let outline = shown(EffectKind::Outline, &[(EffectParameter::Size, 80.0)]);
    let diagonal = |away: usize| (64 + away * 707 / 1000, MIDDLE - away * 707 / 1000);
    for (x, y) in [(64 + 35, MIDDLE), (64, MIDDLE - 35), diagonal(35)] {
        assert!(close(luma(&outline, x, y), 235), "{}", luma(&outline, x, y));
    }
    for (x, y) in [(64 + 46, MIDDLE), (64, MIDDLE - 46), diagonal(46)] {
        assert!(close(luma(&outline, x, y), 60), "{}", luma(&outline, x, y));
    }
    assert!(close(luma(&outline, 64, MIDDLE), 100) && close(luma(&outline, 4, 68), 60));
    let shadow = shown(
        EffectKind::DropShadow,
        &[
            (EffectParameter::Angle, 0.0),
            (EffectParameter::Softness, 0.0),
            (EffectParameter::Opacity, 100.0),
            (EffectParameter::Distance, 40.0),
        ],
    );
    assert!(close(luma(&shadow, 64 + 36, MIDDLE), 16));
    assert!(close(luma(&shadow, 64 + 36, MIDDLE - 28), 60));
}

#[test]
fn a_filled_background_covers_the_gaps_with_the_picture() {
    let mut compositor = compositor();
    let picture = Picture::flat(180);
    let shown = |shade| {
        active(
            EffectKind::BackgroundFill,
            &[(EffectParameter::Shade, shade)],
            0,
        )
    };
    let (clear, dark) = (shown(0.0), shown(60.0));
    let mut at_top = |effects: &[ActiveEffect]| {
        let drawing = Drawing {
            effects,
            ..picture.drawing()
        };
        let frame = compositor.render(&[drawing]).unwrap();
        assert!(close(luma(&frame, 64, MIDDLE), 180));
        luma(&frame, 64, LEFT_OUT)
    };
    assert!(close(at_top(&clear), 180));
    let shaded = at_top(&dark);
    assert!(shaded > 90 && shaded < 140, "{shaded}");
}

#[test]
fn blend_modes_follow_their_formula_on_the_signal() {
    let mut compositor = compositor();
    let signal = |level: u8| (f32::from(level) - 16.0) / 219.0;
    let (back, front) = (Picture::flat(80), Picture::flat(180));
    let (a, b) = (signal(80), signal(180));
    let cases = [
        (BlendMode::Multiply, a * b),
        (BlendMode::Screen, a + b - a * b),
        (BlendMode::Overlay, 2.0 * a * b),
        (BlendMode::Add, (a + b).min(1.0)),
        (BlendMode::Darken, a),
        (BlendMode::Lighten, b),
        (BlendMode::Difference, b - a),
    ];
    for (blend, expected) in cases {
        let above = Drawing {
            blend,
            scale: 0.5,
            ..front.drawing()
        };
        let frame = compositor.render(&[back.drawing(), above]).unwrap();
        let shown = signal(luma(&frame, 64, MIDDLE));
        assert!(
            (shown - expected).abs() < 0.012,
            "{blend:?}: {shown}, not {expected}"
        );
        assert!(close(luma(&frame, 10, MIDDLE), 80));
    }
    let soft = Drawing {
        blend: BlendMode::SoftLight,
        ..front.drawing()
    };
    let shown = luma(
        &compositor.render(&[back.drawing(), soft]).unwrap(),
        64,
        MIDDLE,
    );
    assert!(shown > 85 && shown < 120, "{shown}");
    let alone = Drawing {
        blend: BlendMode::Multiply,
        opacity: 0.0,
        ..front.drawing()
    };
    let frame = compositor.render(&[back.drawing(), alone]).unwrap();
    assert!(close(luma(&frame, 64, MIDDLE), 80));
}

fn changing(
    compositor: &mut Compositor,
    (old, fresh): (&Drawing<'_>, &Drawing<'_>),
    kind: TransitionKind,
    progress: f32,
) -> Nv12Frame {
    let sides = [ClipId::generate(), ClipId::generate()];
    compositor.compose_nested(sides[0], std::slice::from_ref(old));
    compositor.compose_nested(sides[1], std::slice::from_ref(fresh));
    let change = Change {
        kind,
        progress,
        before: Some(sides[0]),
        after: Some(sides[1]),
    };
    let drawing = Drawing {
        pixels: Pixels::Change(change),
        clip: ClipId::generate(),
        opacity: 1.0,
        effects: &[],
        ..*old
    };
    compositor.render(&[drawing]).unwrap()
}

const EVERY: [TransitionKind; 22] = [
    TransitionKind::Dissolve,
    TransitionKind::FadeThroughBlack,
    TransitionKind::SlideLeft,
    TransitionKind::SlideRight,
    TransitionKind::SlideUp,
    TransitionKind::SlideDown,
    TransitionKind::CoverLeft,
    TransitionKind::CoverRight,
    TransitionKind::CoverUp,
    TransitionKind::CoverDown,
    TransitionKind::WipeLeft,
    TransitionKind::WipeRight,
    TransitionKind::WipeUp,
    TransitionKind::WipeDown,
    TransitionKind::Iris,
    TransitionKind::Zoom,
    TransitionKind::Spin,
    TransitionKind::WhipPan,
    TransitionKind::Glitch,
    TransitionKind::FlashWhite,
    TransitionKind::DissolveBlur,
    TransitionKind::DissolveLight,
];

#[test]
fn every_transition_goes_from_one_clip_to_another_of_a_different_size() {
    let mut compositor = compositor();
    let (old, fresh) = (Picture::halves(), Picture::flat(120));
    let old = Drawing {
        fit: Fit::Cover,
        ..old.drawing()
    };
    let fresh = fresh.drawing();
    let ends = [
        (0.0, compositor.render(&[old]).unwrap()),
        (1.0, compositor.render(&[fresh]).unwrap()),
    ];
    for kind in EVERY {
        for (progress, expected) in &ends {
            let frame = changing(&mut compositor, (&old, &fresh), kind, *progress);
            let worst = differs(expected, &frame);
            assert!(worst <= 2, "{kind:?} at {progress} differs by {worst}");
        }
        let frame = changing(&mut compositor, (&old, &fresh), kind, 0.5);
        for (_, end) in &ends {
            assert!(differs(end, &frame) > 20, "{kind:?} does nothing");
        }
    }
}

#[test]
fn transitions_move_in_the_direction_of_their_name() {
    let mut compositor = compositor();
    let pictures = [Picture::flat(60), Picture::flat(180)];
    let [old, fresh] = pictures.each_ref().map(|picture| Drawing {
        fit: Fit::Cover,
        ..picture.drawing()
    });
    let mut arrives = |kind| {
        let frame = changing(&mut compositor, (&old, &fresh), kind, 0.25);
        let spots = [(4, MIDDLE), (123, MIDDLE), (64, 4), (64, 251)];
        let is_fresh = |(x, y)| close(luma(&frame, x, y), 180);
        assert!(close(luma(&frame, 64, MIDDLE), 60));
        spots.map(is_fresh)
    };
    let (left, right) = ([true, false, false, false], [false, true, false, false]);
    let (top, bottom) = ([false, false, true, false], [false, false, false, true]);
    for (kinds, side) in [
        (
            [
                TransitionKind::SlideLeft,
                TransitionKind::CoverLeft,
                TransitionKind::WipeLeft,
            ],
            right,
        ),
        (
            [
                TransitionKind::SlideRight,
                TransitionKind::CoverRight,
                TransitionKind::WipeRight,
            ],
            left,
        ),
        (
            [
                TransitionKind::SlideUp,
                TransitionKind::CoverUp,
                TransitionKind::WipeUp,
            ],
            bottom,
        ),
        (
            [
                TransitionKind::SlideDown,
                TransitionKind::CoverDown,
                TransitionKind::WipeDown,
            ],
            top,
        ),
    ] {
        for kind in kinds {
            assert_eq!(arrives(kind), side, "{kind:?}");
        }
    }
}

#[test]
fn an_adjustment_layer_puts_its_effects_on_everything_below() {
    let mut compositor = compositor();
    let picture = Picture::halves();
    let blur = active(
        EffectKind::GaussianBlur,
        &[(EffectParameter::Amount, 100.0)],
        0,
    );
    let half = Drawing {
        opacity: 0.5,
        ..below(&picture, &blur)
    };
    let layers = [picture.drawing(), below(&picture, &blur)];
    let full = compositor.render(&layers).unwrap();
    let sharp = compositor.render(&layers[..1]).unwrap();
    let mixed = compositor.render(&[picture.drawing(), half]).unwrap();
    let at = |frame: &Nv12Frame| luma(frame, 60, MIDDLE);
    assert!(at(&sharp) < at(&mixed) && at(&mixed) < at(&full));
    let crop = active(EffectKind::Crop, &[(EffectParameter::Left, 25.0)], 0);
    let frame = compositor
        .render(&[picture.drawing(), below(&picture, &crop)])
        .unwrap();
    assert!(close(luma(&frame, 28, MIDDLE), 16) && close(luma(&frame, 36, MIDDLE), 40));
}

#[test]
fn random_effects_repeat_themselves_at_the_same_moment_and_change_with_time() {
    let mut compositor = compositor();
    let picture = Picture::new(|x, y| 60 + u8::try_from(usize::midpoint(x, y)).unwrap());
    let mut shown = |kind, millis| {
        let effects = active(kind, &[(EffectParameter::Amount, 100.0)], millis);
        let drawing = Drawing {
            effects: &effects,
            ..picture.drawing()
        };
        compositor.render(&[drawing]).unwrap()
    };
    for kind in [
        EffectKind::Grain,
        EffectKind::Glitch,
        EffectKind::Shake,
        EffectKind::LightLeak,
    ] {
        let first = shown(kind, 400);
        assert_eq!(differs(&first, &shown(kind, 400)), 0, "{kind:?}");
        assert!(differs(&first, &shown(kind, 1300)) > 4, "{kind:?} is still");
    }
}

#[test]
fn a_clip_with_effects_looks_the_same_inside_a_nested_clip() {
    let mut compositor = compositor();
    let (back, front) = (Picture::halves(), Picture::flat(150));
    let effects = active(EffectKind::DropShadow, &[], 0);
    let worked = Drawing {
        effects: &effects,
        blend: BlendMode::Multiply,
        scale: 0.6,
        opacity: 0.7,
        ..front.drawing()
    };
    let layers = [back.drawing(), worked];
    let loose = compositor.render(&layers).unwrap();
    let holder = ClipId::generate();
    compositor.compose_nested(holder, &layers);
    let nested = Drawing {
        clip: holder,
        pixels: Pixels::Nested,
        ..back.drawing()
    };
    assert!(differs(&loose, &compositor.render(&[nested]).unwrap()) <= 1);
}

#[test]
fn many_effects_on_many_clips_fit_in_one_frame() {
    let mut compositor = compositor();
    let picture = Picture::flat(130);
    let effects: Vec<_> = std::iter::repeat_with(|| active(EffectKind::Glow, &[], 0))
        .take(domain::MAX_EFFECTS)
        .flatten()
        .collect();
    let drawings: Vec<_> = std::iter::repeat_with(|| Drawing {
        effects: &effects,
        ..picture.drawing()
    })
    .take(20)
    .collect();
    let frame = compositor.render(&drawings).unwrap();
    assert!(luma(&frame, 64, MIDDLE) >= 130 && close(luma(&frame, 64, TOP - 40), 16));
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
fn effects_work_on_the_limited_device_of_the_interface() {
    let mut compositor = Compositor::new(interface_gpu(), CANVAS);
    let picture = Picture::flat(150);
    let effects = active(EffectKind::Border, &[(EffectParameter::Size, 50.0)], 0);
    let drawing = Drawing {
        effects: &effects,
        ..picture.drawing()
    };
    let frame = compositor.render(&[drawing]).unwrap();
    assert!(close(luma(&frame, 1, MIDDLE), 235) && close(luma(&frame, 64, MIDDLE), 150));
}

#[test]
fn every_effect_is_accepted_by_the_limited_device_of_the_interface() {
    let mut compositor = Compositor::new(interface_gpu(), CANVAS);
    let picture = Picture::flat(150);
    for kind in [
        EffectKind::BackgroundFill,
        EffectKind::GaussianBlur,
        EffectKind::DirectionalBlur,
        EffectKind::ZoomBlur,
        EffectKind::Sharpen,
        EffectKind::Glow,
        EffectKind::Vignette,
        EffectKind::Grain,
        EffectKind::ChromaticAberration,
        EffectKind::Glitch,
        EffectKind::Mirror,
        EffectKind::Tile,
        EffectKind::Crop,
        EffectKind::RoundedCorners,
        EffectKind::Border,
        EffectKind::DropShadow,
        EffectKind::Shake,
        EffectKind::LightLeak,
        EffectKind::Flash,
        EffectKind::Duotone,
        EffectKind::Outline,
    ] {
        let effects = active(kind, &[], 0);
        let drawing = Drawing {
            effects: &effects,
            ..picture.drawing()
        };
        assert!(compositor.render(&[drawing]).is_ok(), "{kind:?}");
    }
}
