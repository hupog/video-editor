#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Animated, AssetCatalog, AssetFacts, AssetId, BlendMode, CameraMove, CameraPath, Canvas, Clip,
    ClipId, ColorAdjust, Content, Cube, Easing, EditCommand, Fit, KeyScreen, Keyframe, Mask,
    MaskShape, Placement, SeenFrame, SequenceId, Speed, SteadyView, TimeCode, TimeRange, Timeline,
    TrackId, TrackKind,
};
use render::{
    Compositor, Drawing, Grading, MaskArea, Master, MasterKind, Matrix, Nv12Frame, Pixels, Planes,
    SampleDepth, TextImage, TransferCurve, headless_gpu, layers_at,
};
use std::sync::Arc;
use video_surface::GpuHandle;

const CANVAS: (u32, u32) = (64, 128);
const SOURCE: usize = 64;

struct Source {
    planes: [Vec<u8>; 3],
    bytes: usize,
}

impl Source {
    fn eight(luma: impl Fn(usize, usize) -> u8, blue: u8, red: u8) -> Self {
        let chroma = SOURCE * SOURCE / 4;
        Self {
            planes: [
                (0..SOURCE * SOURCE)
                    .map(|index| luma(index % SOURCE, index / SOURCE))
                    .collect(),
                vec![blue; chroma],
                vec![red; chroma],
            ],
            bytes: 1,
        }
    }

    fn ten(luma: u16) -> Self {
        let fill = |value: u16, count: usize| value.to_le_bytes().repeat(count);
        let chroma = SOURCE * SOURCE / 4;
        Self {
            planes: [
                fill(luma, SOURCE * SOURCE),
                fill(512, chroma),
                fill(512, chroma),
            ],
            bytes: 2,
        }
    }

    fn drawing(&self, transfer: TransferCurve, rotation_degrees: i32) -> Drawing<'_> {
        Drawing {
            clip: ClipId::generate(),
            pixels: Pixels::Video(Planes {
                size: (64, 64),
                data: [&self.planes[0], &self.planes[1], &self.planes[2]],
                strides: [SOURCE, SOURCE / 2, SOURCE / 2].map(|stride| stride * self.bytes),
                alpha: None,
                depth: if self.bytes == 2 {
                    SampleDepth::Ten
                } else {
                    SampleDepth::Eight
                },
                matrix: if transfer == TransferCurve::Sdr {
                    Matrix::Bt709
                } else {
                    Matrix::Bt2020
                },
                transfer,
                full_range: false,
                rotation_degrees,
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

const HELD: SteadyView = SteadyView {
    turn: 0.1,
    zoom: 1.25,
    x: 0.05,
    y: -0.03,
};

fn steadied(mut drawing: Drawing<'_>, view: SteadyView) -> Drawing<'_> {
    if let Pixels::Video(planes) = &mut drawing.pixels {
        planes.steady = Some(view);
    }
    drawing
}

fn luma(frame: &Nv12Frame, x: usize, y: usize) -> u8 {
    frame.luma[y * frame.stride + x]
}

fn close(actual: u8, expected: u8) -> bool {
    actual.abs_diff(expected) <= 2
}

#[test]
fn frames_keep_color_position_rotation_and_brightness() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);

    let plain = Source::eight(|_, _| 120, 100, 160);
    let frame = compositor
        .render(&[plain.drawing(TransferCurve::Sdr, 0)])
        .unwrap();
    assert!(close(luma(&frame, 32, 64), 120));
    assert!(close(luma(&frame, 32, 10), 16));
    let center = 32 * frame.stride + 32;
    assert!(close(frame.chroma[center], 100) && close(frame.chroma[center + 1], 160));

    let top_left = Source::eight(|x, y| if x < 32 && y < 32 { 200 } else { 40 }, 128, 128);
    for (rotation, bright) in [
        (0, (16, 48)),
        (90, (48, 48)),
        (180, (48, 80)),
        (270, (16, 80)),
    ] {
        let frame = compositor
            .render(&[top_left.drawing(TransferCurve::Sdr, rotation)])
            .unwrap();
        for corner in [(16, 48), (48, 48), (48, 80), (16, 80)] {
            let expected = if corner == bright { 200 } else { 40 };
            let actual = luma(&frame, corner.0, corner.1);
            assert!(
                close(actual, expected),
                "{rotation} degrees at {corner:?}: {actual}"
            );
        }
    }

    let mut half = plain.drawing(TransferCurve::Sdr, 0);
    half.opacity = 0.0;
    assert!(close(
        luma(&compositor.render(&[half]).unwrap(), 32, 64),
        16
    ));

    let mut last = 0;
    for level in [64, 300, 500, 721, 940] {
        let gray = Source::ten(level);
        let frame = compositor
            .render(&[gray.drawing(TransferCurve::Hlg, 0)])
            .unwrap();
        let shown = luma(&frame, 32, 64);
        assert!(shown > last, "level {level} gives {shown} after {last}");
        last = shown;
    }
    assert!((200..=235).contains(&last), "HDR white gives {last}");
}

#[test]
fn a_green_screen_shows_what_is_behind_and_keeps_the_person() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let behind = Source::eight(|_, _| 200, 128, 128);
    let screen = Source::eight(|_, _| 133, 88, 70);
    let skin = Source::eight(|_, _| 150, 110, 155);
    let mut keyed = |source: &Source, key| {
        let mut front = source.drawing(TransferCurve::Sdr, 0);
        front.color.key = key;
        let layers = [behind.drawing(TransferCurve::Sdr, 0), front];
        luma(&compositor.render(&layers).unwrap(), 32, 64)
    };
    assert!(close(keyed(&screen, KeyScreen::None), 133));
    assert!(close(keyed(&screen, KeyScreen::Green), 200));
    assert!(close(keyed(&screen, KeyScreen::Blue), 133));
    assert!(close(keyed(&skin, KeyScreen::Green), 150));
}

#[test]
fn shadows_highlights_and_vignette_change_only_their_part() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let halves = Source::eight(|x, _| if x < 32 { 45 } else { 215 }, 128, 128);
    let mut drawn = |change: fn(&mut ColorAdjust)| {
        let mut drawing = halves.drawing(TransferCurve::Sdr, 0);
        change(&mut drawing.color);
        let frame = compositor.render(&[drawing]).unwrap();
        (
            luma(&frame, 28, 64),
            luma(&frame, 36, 64),
            luma(&frame, 62, 34),
        )
    };
    let (dark, bright, _) = drawn(|_| {});
    let lifted = drawn(|color| color.shadows = 1.0);
    assert!(lifted.0 > dark + 8 && close(lifted.1, bright));
    let lowered = drawn(|color| color.highlights = -1.0);
    assert!(close(lowered.0, dark) && lowered.1 + 15 < bright);
    let shaded = drawn(|color| color.vignette = 0.8);
    assert!(close(shaded.1, bright) && shaded.2 + 60 < bright);
}

#[test]
fn tints_curves_and_color_files_reach_their_tones() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let halves = Source::eight(|x, _| if x < 32 { 45 } else { 215 }, 128, 128);
    let mut drawn = |change: fn(&mut ColorAdjust)| {
        let mut drawing = halves.drawing(TransferCurve::Sdr, 0);
        change(&mut drawing.color);
        let frame = compositor.render(&[drawing]).unwrap();
        let red = |x: usize| frame.chroma[32 * frame.stride + x + 1];
        (luma(&frame, 16, 64), luma(&frame, 48, 64), red(16), red(48))
    };
    let (dark, bright, gray, _) = drawn(|_| {});
    let warm = drawn(|color| color.highlight_tint = [0.15, 0.0, -0.15]);
    assert!(close(warm.2, gray) && warm.3 > gray + 5);
    let cold = drawn(|color| color.shadow_tint = [-0.1, 0.0, 0.1]);
    assert!(cold.2 + 5 < gray && close(cold.3, gray));
    let raised = drawn(|color| color.curve = [0.1, 0.1, 0.0, 0.0, 0.0]);
    assert!(raised.0 > dark + 10 && close(raised.1, bright));

    let negative: Vec<_> = (0..8_u8)
        .map(|index| [0, 1, 2].map(|axis| 1.0 - f32::from(index >> axis & 1)))
        .collect();
    let cube = Cube {
        size: 2,
        colors: negative,
    };
    for (strength, expected) in [(1.0, 251 - dark), (0.0, dark)] {
        let mut drawing = halves.drawing(TransferCurve::Sdr, 0);
        drawing.grading = Some(Grading {
            name: "negative",
            cube: &cube,
            strength,
        });
        let frame = compositor.render(&[drawing]).unwrap();
        assert!(close(luma(&frame, 16, 64), expected));
    }
    let sample = compositor.sample().unwrap();
    assert_eq!(sample.len(), 128 * 128 * 4);
    let middle = 64 * 128 * 4;
    assert!(sample[middle + 32 * 4] < sample[middle + 96 * 4]);
}

#[test]
fn masks_hide_the_outside_and_adjustments_change_what_is_below() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let behind = Source::eight(|_, _| 60, 128, 128);
    let front = Source::eight(|_, _| 200, 128, 128);
    let mask = |shape, inverted| {
        Some(MaskArea {
            shape,
            x: 0.25,
            y: 0.5,
            width: 0.5,
            height: 1.0,
            feather: 0.0,
            inverted,
        })
    };
    let mut drawn = |mask| {
        let mut masked = front.drawing(TransferCurve::Sdr, 0);
        masked.mask = mask;
        let layers = [behind.drawing(TransferCurve::Sdr, 0), masked];
        let frame = compositor.render(&layers).unwrap();
        [(16, 64), (48, 64), (2, 34)].map(|(x, y)| luma(&frame, x, y))
    };
    let near = |found: [u8; 3], wanted: [u8; 3]| {
        let pairs = found.into_iter().zip(wanted);
        pairs
            .into_iter()
            .all(|(found, wanted)| close(found, wanted))
    };
    assert!(near(drawn(None), [200, 200, 200]));
    assert!(near(
        drawn(mask(MaskShape::Rectangle, false)),
        [200, 60, 200]
    ));
    assert!(near(drawn(mask(MaskShape::Ellipse, false)), [200, 60, 60]));
    assert!(near(drawn(mask(MaskShape::Rectangle, true)), [60, 200, 60]));

    let mut adjustment = front.drawing(TransferCurve::Sdr, 0);
    adjustment.pixels = Pixels::Below;
    adjustment.color.exposure = 1.0;
    adjustment.mask = mask(MaskShape::Rectangle, false);
    let layers = [
        behind.drawing(TransferCurve::Sdr, 0),
        adjustment,
        Drawing {
            y: 0.45,
            ..front.drawing(TransferCurve::Sdr, 0)
        },
    ];
    let frame = compositor.render(&layers).unwrap();
    assert!(luma(&frame, 16, 40) > 75);
    assert!(close(luma(&frame, 48, 40), 60));
    assert!(close(luma(&frame, 16, 120), 200));
}

fn layer_with(mask: Mask) -> Timeline {
    let track = TrackId::generate();
    let length = TimeCode::from_millis(1000);
    let start = TimeCode::from_millis(500);
    let mut clip = Clip::new(ClipId::generate(), start, length, Content::Adjustment);
    clip.mask = Some(mask);
    let commands = [
        EditCommand::AddTrack {
            id: track,
            kind: TrackKind::Video,
            name: "V1".into(),
            index: 0,
        },
        EditCommand::AddClips {
            clips: vec![(track, clip)],
            placement: Placement::Strict,
        },
    ];
    let empty = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    domain::apply(&empty, &commands, &AssetCatalog::new()).unwrap()
}

#[test]
fn a_moving_mask_is_drawn_where_it_is_at_each_moment() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let behind = Source::eight(|_, _| 60, 128, 128);
    let keyframe = |millis, value| Keyframe {
        at: TimeCode::from_millis(millis),
        value,
        easing: Easing::Linear,
    };
    let timeline = layer_with(Mask {
        shape: MaskShape::Ellipse,
        x: Animated::Keyframes(vec![keyframe(0, 0.25), keyframe(1000, 0.75)]),
        y: Animated::Fixed(0.5),
        width: Animated::Fixed(0.25),
        height: Animated::Fixed(0.125),
        feather: 0.0,
        inverted: false,
        follows: false,
    });
    for (millis, lit) in [(500, 16), (1000, 32), (1499, 48)] {
        let layers = layers_at(&timeline, TimeCode::from_millis(millis));
        let mut adjustment = behind.drawing(TransferCurve::Sdr, 0);
        adjustment.pixels = Pixels::Below;
        adjustment.color.exposure = 1.0;
        adjustment.mask = layers[0].mask;
        let below = behind.drawing(TransferCurve::Sdr, 0);
        let frame = compositor.render(&[below, adjustment]).unwrap();
        for x in [16, 32, 48] {
            let shown = luma(&frame, x, 64);
            assert_eq!(shown > 75, x == lit, "{shown} at {x}, {millis} ms");
        }
    }
}

#[test]
fn pixelation_hides_the_detail_of_videos_and_of_what_is_below_a_mask() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let stripes = Source::eight(|x, _| if x % 4 < 2 { 60 } else { 180 }, 128, 128);
    let detail = |frame: &Nv12Frame, from: usize| {
        let row = (from..from + 12).map(|x| luma(frame, x, 64));
        row.clone().max().unwrap() - row.min().unwrap()
    };
    let sharp = stripes.drawing(TransferCurve::Sdr, 0);
    assert!(detail(&compositor.render(&[sharp]).unwrap(), 8) > 100);

    let mut pixelated = sharp;
    pixelated.color.pixelate = 1.0;
    let frame = compositor.render(&[pixelated]).unwrap();
    assert!(detail(&frame, 8) < 45, "{}", detail(&frame, 8));

    pixelated.pixels = Pixels::Below;
    pixelated.mask = Some(MaskArea {
        shape: MaskShape::Rectangle,
        x: 0.25,
        y: 0.5,
        width: 0.5,
        height: 1.0,
        feather: 0.0,
        inverted: false,
    });
    let frame = compositor.render(&[sharp, pixelated]).unwrap();
    assert!(detail(&frame, 8) < 45, "{}", detail(&frame, 8));
    assert!(detail(&frame, 44) > 100);
}

#[test]
fn a_frame_draws_a_bounded_number_of_nested_clips_apart() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let white = Source::eight(|_, _| 235, 128, 128);
    let mut shown = |extra: usize| {
        let mut last = ClipId::generate();
        for _ in 0..extra {
            last = ClipId::generate();
            compositor.compose_nested(last, &[white.drawing(TransferCurve::Sdr, 0)]);
        }
        let nested = Drawing {
            clip: last,
            pixels: Pixels::Nested,
            ..white.drawing(TransferCurve::Sdr, 0)
        };
        luma(&compositor.render(&[nested]).unwrap(), 32, 64)
    };
    assert!(shown(32) > 200);
    assert!(shown(33) < 20);
    assert!(shown(32) > 200);
}

#[test]
fn the_picture_is_drawn_on_the_limited_device_of_the_interface() {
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
    let gpu = GpuHandle { device, queue };
    let mut compositor = Compositor::new(gpu.clone(), CANVAS);
    let plain = Source::eight(|_, _| 120, 128, 128);
    let frame = compositor
        .render(&[steadied(plain.drawing(TransferCurve::Sdr, 0), HELD)])
        .unwrap();
    assert!(close(luma(&frame, 32, 64), 120));
    let master = Master::new(gpu, CANVAS, MasterKind::TenBitSignal).unwrap();
    let pixels = master.read(compositor.composed()).unwrap().pixels;
    let [level, blue, red, _] = pixels[64 * 64 + 32];
    assert!(level.abs_diff(480) <= 2, "{level}");
    assert!(blue.abs_diff(512) <= 1 && red.abs_diff(512) <= 1);
    let letters = TextImage {
        width: 32,
        height: 32,
        pixels: Arc::new(vec![255; 32 * 32 * 4]),
        center_x: 32,
        center_y: 64,
    };
    let title = Drawing {
        pixels: Pixels::Text(&letters),
        ..plain.drawing(TransferCurve::Sdr, 0)
    };
    let frame = compositor.render(&[title]).unwrap();
    assert!(close(luma(&frame, 32, 64), 235) && close(luma(&frame, 4, 64), 16));
}

#[test]
fn a_master_keeps_the_ten_bits_of_the_source() {
    let gpu = headless_gpu().unwrap();
    let mut compositor = Compositor::new(gpu.clone(), CANVAS);
    let master = Master::new(gpu.clone(), CANVAS, MasterKind::TenBitSignal).unwrap();
    let colors = Master::new(gpu.clone(), CANVAS, MasterKind::Colors).unwrap();
    let mut found = Vec::new();
    for level in 500..516 {
        let source = Source::ten(level);
        compositor.compose(&[source.drawing(TransferCurve::Sdr, 0)]);
        found.push(master.read(compositor.composed()).unwrap().pixels[64 * 64 + 32][0]);
    }
    let expected: Vec<u16> = (500..516).collect();
    assert!(
        found
            .iter()
            .zip(&expected)
            .all(|(a, b)| a.abs_diff(*b) <= 1),
        "{found:?}"
    );
    found.dedup();
    assert!(found.len() >= 14, "{found:?}");
    let [red, green, blue, _] = colors.read(compositor.composed()).unwrap().pixels[64 * 64 + 32];
    assert!(
        red.abs_diff(131) <= 1 && red == green && green == blue,
        "{red}"
    );
    assert!(Master::new(gpu, (8192, 8192), MasterKind::Colors).is_err());
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "places inside a tiny picture"
)]
fn a_steadied_picture_shows_what_the_camera_saw_there_and_keeps_its_frame() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);
    let slope = |x: usize, y: usize| u8::try_from(30 + 2 * x + y).unwrap();
    let source = Source::eight(slope, 128, 128);
    for rotation in [0, 90, 180, 270] {
        let drawing = || source.drawing(TransferCurve::Sdr, rotation);
        let plain = compositor.render(&[drawing()]).unwrap();
        let steady = compositor.render(&[steadied(drawing(), HELD)]).unwrap();
        for (x, y) in [(10, 45), (32, 64), (50, 80), (20, 85)] {
            let place = [(x as f32 + 0.5) / 64.0, (y as f32 - 32.0 + 0.5) / 64.0];
            let from = HELD.source_of(place, 1.0).map(|side| side * 64.0);
            let seen = luma(&plain, from[0] as usize, from[1] as usize + 32);
            let shown = luma(&steady, x, y);
            assert!(
                shown.abs_diff(seen) <= 5,
                "{rotation} {x},{y}: {shown} {seen}"
            );
        }
        assert!(close(luma(&steady, 32, 28), 16) && !close(luma(&steady, 32, 34), 16));
    }
}

#[test]
fn a_mask_measured_on_the_picture_moves_with_the_steadied_picture() {
    let asset = AssetId::generate();
    let ms = TimeCode::from_millis;
    let range = TimeRange::new(ms(0), ms(1000)).unwrap();
    let frames: Vec<_> = (0..30_u8)
        .map(|frame| SeenFrame {
            at: ms(i64::from(frame) * 33),
            moved: Some(CameraMove {
                x: if frame % 6 < 3 { 0.02 } else { -0.02 },
                ..CameraMove::default()
            }),
        })
        .collect();
    let path = CameraPath::new(asset, range, (64, 64), &frames).unwrap();
    let mut clip = Clip::new(
        ClipId::generate(),
        ms(0),
        ms(990),
        Content::Asset {
            asset_id: asset,
            source_start: ms(0),
            speed: Speed::NORMAL,
        },
    );
    clip.mask = Some(Mask {
        shape: MaskShape::Ellipse,
        x: Animated::Fixed(0.4),
        y: Animated::Fixed(0.5),
        width: Animated::Fixed(0.2),
        height: Animated::Fixed(0.2),
        feather: 0.0,
        inverted: false,
        follows: true,
    });
    let track = TrackId::generate();
    let facts = AssetFacts {
        duration: Some(ms(1000)),
        has_video: true,
        has_audio: false,
    };
    let catalog = AssetCatalog::from([(asset, facts)]);
    let commands = [
        EditCommand::AddTrack {
            id: track,
            kind: TrackKind::Video,
            name: "V1".into(),
            index: 0,
        },
        EditCommand::Stabilise {
            clip: clip.id,
            strength: Some(0.5),
            path: Some(Arc::new(path)),
        },
    ];
    let place = EditCommand::AddClips {
        clips: vec![(track, clip)],
        placement: Placement::Strict,
    };
    let [first, second] = commands;
    let empty = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    let timeline = domain::apply(&empty, &[first, place, second], &catalog).unwrap();
    let mut furthest = 0.0_f32;
    for at in 0..9 {
        let layers = layers_at(&timeline, ms(500 + at * 33));
        let (view, mask) = (layers[0].steady.unwrap(), layers[0].mask.unwrap());
        let view = view.at(ms(500 + at * 33)).view;
        let [x, y] = view.shown_at([0.4, 0.5], 1.0);
        assert!((mask.x - x).abs() < 1e-5 && (mask.y - y).abs() < 1e-5);
        assert!(mask.width > 0.2);
        furthest = furthest.max((mask.x - 0.4).abs());
    }
    assert!(furthest > 0.01, "{furthest}");
}
