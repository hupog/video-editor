#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Animated, BlendMode, ClipId, ColorAdjust, ColorCurves, ColorStep, Fit, Mask, MaskShape,
    TimeCode, Tone,
};
use render::{
    ActiveEffect, Compositor, Drawing, Matrix, Nv12Frame, Pixels, Planes, SampleDepth,
    TransferCurve, headless_gpu,
};
use video_surface::GpuHandle;

const CANVAS: (u32, u32) = (128, 128);
const SIDE: usize = 128;
const SKIN: [f32; 3] = [0.8, 0.6, 0.48];
const BLUE: [f32; 3] = [0.2, 0.4, 0.8];

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value fits a byte"
)]
fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn encoded([red, green, blue]: [f32; 3]) -> [u8; 3] {
    let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    [
        byte(16.0 + 219.0 * light),
        byte(128.0 + 224.0 * (blue - light) / 1.8556),
        byte(128.0 + 224.0 * (red - light) / 1.5748),
    ]
}

struct Picture([Vec<u8>; 3]);

impl Picture {
    fn halves(left: [f32; 3], right: [f32; 3]) -> Self {
        let (left, right) = (encoded(left), encoded(right));
        Self(
            [(0, SIDE), (1, SIDE / 2), (2, SIDE / 2)].map(|(plane, side)| {
                let color = |index: usize| {
                    if index % side < side / 2 {
                        left[plane]
                    } else {
                        right[plane]
                    }
                };
                (0..side * side).map(color).collect()
            }),
        )
    }

    fn plain(color: [f32; 3]) -> Self {
        Self::halves(color, color)
    }

    fn drawing<'a>(&'a self, effects: &'a [ActiveEffect]) -> Drawing<'a> {
        Drawing {
            clip: ClipId::generate(),
            pixels: Pixels::Video(Planes {
                size: CANVAS,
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
            fit: Fit::Cover,
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
            color: ColorAdjust::default(),
            grading: None,
            mask: None,
            effects,
            blend: BlendMode::Normal,
        }
    }
}

fn steps(steps: &[ColorStep]) -> Vec<ActiveEffect> {
    let active = |step| ActiveEffect::graded(step, TimeCode::ZERO, None);
    steps.iter().map(active).collect()
}

fn color(frame: &Nv12Frame, x: usize, y: usize) -> [f32; 3] {
    let light = (f32::from(frame.luma[y * frame.stride + x]) - 16.0) / 219.0;
    let start = y / 2 * frame.stride + x / 2 * 2;
    let part = |index: usize| (f32::from(frame.chroma[start + index]) - 128.0) / 224.0;
    let (red, blue) = (light + part(1) * 1.5748, light + part(0) * 1.8556);
    [red, (light - 0.2126 * red - 0.0722 * blue) / 0.7152, blue]
}

fn is_near(actual: [f32; 3], expected: [f32; 3], limit: f32) -> bool {
    let pairs = actual.iter().zip(expected);
    pairs.into_iter().all(|(a, b)| (a - b).abs() <= limit)
}

fn rendered(compositor: &mut Compositor, picture: &Picture, done: &[ColorStep]) -> Nv12Frame {
    let effects = steps(done);
    compositor.render(&[picture.drawing(&effects)]).unwrap()
}

fn compositor() -> Compositor {
    Compositor::new(headless_gpu().unwrap(), CANVAS)
}

const LEFT: usize = 24;
const RIGHT: usize = 104;

#[test]
fn a_step_that_changes_almost_nothing_keeps_every_color() {
    let picture = Picture::halves(SKIN, BLUE);
    let mut compositor = compositor();
    let nearly = ColorStep {
        curves: ColorCurves {
            red: vec![[0.5, 0.5]],
            hue_hue: vec![[0.5, 0.0]],
            ..ColorCurves::default()
        },
        ..ColorStep::default()
    };
    let steps = vec![nearly; 4];
    let frame = rendered(&mut compositor, &picture, &steps);
    assert!(is_near(color(&frame, LEFT, 60), SKIN, 0.012));
    assert!(is_near(color(&frame, RIGHT, 60), BLUE, 0.012));
}

#[test]
fn every_channel_follows_its_own_curve_and_the_light_curve_all_of_them() {
    let picture = Picture::plain([0.5; 3]);
    let mut compositor = compositor();
    let mut step = ColorStep::default();
    step.curves.red = vec![[0.5, 0.6]];
    step.curves.blue = vec![[0.5, 0.35]];
    let frame = rendered(&mut compositor, &picture, &[step.clone()]);
    assert!(is_near(color(&frame, 60, 60), [0.6, 0.5, 0.35], 0.015));
    step.curves = ColorCurves {
        light: vec![[0.5, 0.7]],
        ..ColorCurves::default()
    };
    let frame = rendered(&mut compositor, &picture, &[step]);
    assert!(is_near(color(&frame, 60, 60), [0.7; 3], 0.015));
}

#[test]
fn curves_by_hue_change_only_their_hue() {
    let picture = Picture::halves(SKIN, BLUE);
    let mut compositor = compositor();
    let blue_only = |y: f32| vec![[0.45, 0.0], [0.61, y], [0.75, 0.0]];
    let mut show = |curves: ColorCurves| {
        let step = ColorStep {
            curves,
            ..ColorStep::default()
        };
        let frame = rendered(&mut compositor, &picture, &[step]);
        assert!(is_near(color(&frame, LEFT, 60), SKIN, 0.015));
        color(&frame, RIGHT, 60)
    };
    let gray = show(ColorCurves {
        hue_saturation: blue_only(-1.0),
        ..ColorCurves::default()
    });
    assert!((gray[0] - gray[2]).abs() < 0.03, "{gray:?}");
    let turned = show(ColorCurves {
        hue_hue: blue_only(-0.8),
        ..ColorCurves::default()
    });
    assert!(turned[1] > turned[2], "{turned:?}");
    let dark = show(ColorCurves {
        hue_light: blue_only(-1.0),
        ..ColorCurves::default()
    });
    assert!((dark[2] - 0.4).abs() < 0.02, "{dark:?}");
    let vivid = show(ColorCurves {
        saturation_saturation: vec![[0.45, 0.0], [0.7, 0.5]],
        ..ColorCurves::default()
    });
    assert!(vivid[2] - vivid[0] > 0.8, "{vivid:?}");
}

#[test]
fn one_tone_is_corrected_alone_or_left_alone() {
    let picture = Picture::halves(SKIN, BLUE);
    let mut compositor = compositor();
    let gray = |tone| ColorStep {
        saturation: 0.0,
        tone: Some(tone),
        ..ColorStep::default()
    };
    let frame = rendered(&mut compositor, &picture, &[gray(Tone::SKIN)]);
    assert!(is_near(color(&frame, RIGHT, 60), BLUE, 0.015));
    let skin = color(&frame, LEFT, 60);
    assert!((skin[0] - skin[2]).abs() < 0.02, "{skin:?}");
    let others = Tone {
        inverted: true,
        ..Tone::SKIN
    };
    let frame = rendered(&mut compositor, &picture, &[gray(others)]);
    assert!(is_near(color(&frame, LEFT, 60), SKIN, 0.015));
    let sky = rendered(&mut compositor, &picture, &[gray(Tone::SKY)]);
    assert!(is_near(color(&sky, LEFT, 60), SKIN, 0.015));
    let blue = color(&sky, RIGHT, 60);
    assert!((blue[0] - blue[2]).abs() < 0.02, "{blue:?}");
}

#[test]
fn steps_work_in_order_with_their_strength() {
    let picture = Picture::plain(BLUE);
    let mut compositor = compositor();
    let gray = ColorStep {
        saturation: 0.0,
        ..ColorStep::default()
    };
    let red = ColorStep {
        highlight_tint: [0.2, 0.0, 0.0],
        midtone_tint: [0.2, 0.0, 0.0],
        ..ColorStep::default()
    };
    let last_is_red = rendered(&mut compositor, &picture, &[gray.clone(), red.clone()]);
    let last_is_gray = rendered(&mut compositor, &picture, &[red, gray.clone()]);
    let tinted = color(&last_is_red, 60, 60);
    assert!(tinted[0] - tinted[2] > 0.1, "{tinted:?}");
    let plain = color(&last_is_gray, 60, 60);
    assert!((plain[0] - plain[2]).abs() < 0.02, "{plain:?}");
    let half = ColorStep {
        strength: 0.5,
        ..gray
    };
    let [red, _, blue] = color(&rendered(&mut compositor, &picture, &[half]), 60, 60);
    assert!(red > 0.25 && blue < 0.75 && blue > red + 0.1);
}

#[test]
fn a_mask_stays_on_the_picture_when_the_clip_moves() {
    let picture = Picture::plain([0.4; 3]);
    let mut compositor = compositor();
    let step = ColorStep {
        exposure: 1.0,
        mask: Some(Mask {
            shape: MaskShape::Rectangle,
            x: Animated::Fixed(0.25),
            y: Animated::Fixed(0.5),
            width: Animated::Fixed(0.5),
            height: Animated::Fixed(1.0),
            feather: 0.0,
            inverted: false,
            follows: false,
        }),
        ..ColorStep::default()
    };
    let effects = steps(&[step]);
    let still = compositor.render(&[picture.drawing(&effects)]).unwrap();
    assert!(color(&still, LEFT, 60)[0] > 0.5 && color(&still, RIGHT, 60)[0] < 0.42);
    let turned = Drawing {
        rotation_degrees: 180.0,
        ..picture.drawing(&effects)
    };
    let frame = compositor.render(&[turned]).unwrap();
    assert!(color(&frame, LEFT, 60)[0] < 0.42 && color(&frame, RIGHT, 60)[0] > 0.5);
}

#[test]
fn log_recordings_show_middle_gray_as_middle_gray() {
    let mut compositor = compositor();
    let gray = 0.4614;
    for (transfer, code) in [
        (TransferCurve::SLog3, 0.410_557),
        (TransferCurve::CLog3, 0.343_389),
        (TransferCurve::VLog, 0.423_311),
        (TransferCurve::DLog, 0.398_765),
    ] {
        for full_range in [false, true] {
            let level = byte(code * if full_range { 255.0 } else { 1023.0 / 4.0 });
            let luma = vec![level; SIDE * SIDE];
            let chroma = vec![128; SIDE * SIDE / 4];
            let picture = Picture([luma, chroma.clone(), chroma]);
            let mut drawing = picture.drawing(&[]);
            let Pixels::Video(planes) = &mut drawing.pixels else {
                panic!("the picture is a video");
            };
            planes.transfer = transfer;
            planes.full_range = full_range;
            let shown = color(&compositor.render(&[drawing]).unwrap(), 60, 60);
            assert!(is_near(shown, [gray; 3], 0.02), "{transfer:?} {shown:?}");
        }
    }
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
fn steps_work_on_the_limited_device_of_the_interface() {
    let mut compositor = Compositor::new(interface_gpu(), CANVAS);
    let mut step = ColorStep {
        tone: Some(Tone::default()),
        ..ColorStep::default()
    };
    step.curves.light = vec![[0.5, 0.7]];
    let frame = rendered(&mut compositor, &Picture::plain([0.5; 3]), &[step]);
    assert!(is_near(color(&frame, 60, 60), [0.7; 3], 0.02));
}
