#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    Animated, AssetCatalog, BlendMode, Canvas, Clip, ClipId, ColorAdjust, Content, Count,
    EditCommand, Effect, EffectKind, EffectParameter, Fit, Graphic, MaskShape, Motion, MotionKind,
    Placement, Reveal, SequenceId, Shape, ShapeKind, ShapeOutline, StyleId, TextAlign, TextBox,
    TextShadow, TextStyle, TimeCode, Timeline, Title, TrackId, TrackKind,
};
use render::{
    Compositor, Drawing, Layer, MaskArea, Nv12Frame, Pixels, TextEngine, TextImage, Written,
    headless_gpu, layers_at,
};
use std::sync::Arc;

const CANVAS: (u32, u32) = (360, 640);

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn drawn(design: &TextStyle, text: &str, reveal: Reveal) -> Arc<TextImage> {
    TextEngine::default().title(text, Written { design, reveal }, CANVAS)
}

fn visible(image: &TextImage) -> usize {
    let pixels = image.pixels.as_chunks::<4>().0;
    pixels.iter().filter(|pixel| pixel[3] > 0).count()
}

fn shape(kind: ShapeKind) -> Shape {
    Shape {
        kind,
        width: 0.5,
        height: 0.5,
        roundness: 0.0,
        fill: Some([200, 40, 90]),
        outline: None,
        fills_up: false,
    }
}

fn timeline(content: Content, graphic: Graphic) -> Timeline {
    let canvas = Canvas::VERTICAL.with_size(CANVAS.0, CANVAS.1);
    let empty = Timeline::new(SequenceId::generate(), canvas).unwrap();
    let track = TrackId::generate();
    let mut clip = Clip::new(ClipId::generate(), TimeCode::ZERO, ms(4000), content);
    clip.graphic = graphic;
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
    domain::apply(&empty, &commands, &AssetCatalog::new()).unwrap()
}

struct Stage {
    compositor: Compositor,
    text: TextEngine,
}

impl Stage {
    fn new() -> Self {
        Self {
            compositor: Compositor::new(headless_gpu().unwrap(), CANVAS),
            text: TextEngine::default(),
        }
    }

    fn shown(&mut self, timeline: &Timeline, at: i64, mask: Option<MaskArea>) -> Nv12Frame {
        let layers = layers_at(timeline, ms(at));
        let images: Vec<_> = layers
            .iter()
            .filter_map(|layer| {
                self.text
                    .layer(&layer.source, timeline.text_style(), CANVAS)
            })
            .collect();
        let drawings: Vec<_> = layers
            .iter()
            .zip(&images)
            .map(|(layer, image)| Drawing {
                mask,
                ..drawing(layer, image)
            })
            .collect();
        self.compositor.render(&drawings).unwrap()
    }
}

fn drawing<'a>(layer: &'a Layer<'_>, image: &'a TextImage) -> Drawing<'a> {
    Drawing {
        clip: layer.clip,
        pixels: Pixels::Text(image),
        fit: Fit::Contain,
        x: layer.x,
        y: layer.y,
        scale: layer.scale,
        rotation_degrees: layer.rotation_degrees,
        opacity: layer.opacity,
        color: ColorAdjust::default(),
        grading: None,
        mask: None,
        effects: &layer.effects,
        blend: layer.blend,
    }
}

fn luma(frame: &Nv12Frame, x: usize, y: usize) -> u8 {
    frame.luma[y * frame.stride + x]
}

fn lit_rows(frame: &Nv12Frame) -> Vec<usize> {
    let rows = frame.luma.chunks(frame.stride).enumerate();
    rows.filter(|(_, row)| row.iter().any(|value| *value > 60))
        .map(|(index, _)| index)
        .collect()
}

#[test]
fn the_letters_and_words_appear_without_moving_the_rest() {
    let design = TextStyle::default();
    let text = "Uno dos tres cuatro";
    let whole = drawn(&design, text, Reveal::Everything);
    let mut last = 0;
    for reveal in [
        Reveal::Words(0.0),
        Reveal::Letters(0.1),
        Reveal::Words(0.25),
        Reveal::Words(0.6),
        Reveal::Everything,
    ] {
        let image = drawn(&design, text, reveal);
        assert_eq!((image.width, image.height), (whole.width, whole.height));
        let seen = visible(&image);
        assert!(seen > last || reveal == Reveal::Words(0.0), "{reveal:?}");
        last = seen;
    }
    assert_eq!(drawn(&design, text, Reveal::Letters(1.0)), whole);
    assert_eq!(visible(&drawn(&design, text, Reveal::Words(0.0))), 0);
}

#[test]
fn the_box_the_shadow_and_the_outline_have_their_colors() {
    let plain = TextStyle {
        outline_width: 0.0,
        ..TextStyle::default()
    };
    let has = |design: &TextStyle, color: [u8; 4]| {
        let image = drawn(design, "Hola", Reveal::Everything);
        let pixels = image.pixels.as_chunks::<4>().0;
        pixels.iter().filter(|pixel| **pixel == color).count()
    };
    let outlined = TextStyle {
        outline: [255, 0, 0],
        outline_width: 0.2,
        ..plain.clone()
    };
    assert!(has(&outlined, [255, 0, 0, 255]) > 200 && has(&outlined, [255; 4]) > 100);
    let boxed = TextStyle {
        background: Some(TextBox {
            color: [0, 0, 255],
            opacity: 1.0,
            padding: 0.4,
            roundness: 0.5,
        }),
        ..plain.clone()
    };
    assert!(has(&boxed, [0, 0, 255, 255]) > 1000);
    let shaded = TextStyle {
        shadow: Some(TextShadow {
            color: [0, 255, 0],
            opacity: 1.0,
            distance: 0.15,
            blur: 0.0,
            angle: 45.0,
        }),
        ..plain.clone()
    };
    assert!(has(&shaded, [0, 255, 0, 255]) > 100);
    assert_eq!(has(&plain, [0, 255, 0, 255]), 0);
}

#[test]
fn lines_are_aligned_spaced_and_sized_apart() {
    let with = |change: fn(&mut TextStyle)| {
        let mut design = TextStyle::default();
        change(&mut design);
        drawn(&design, "Ana\nDirectora", Reveal::Everything)
    };
    let usual = with(|_| {});
    let left = with(|design| design.align = TextAlign::Left);
    let right = with(|design| design.align = TextAlign::Right);
    assert!(left.width < usual.width && left.width == right.width);
    assert!(left.center_x < usual.center_x && usual.center_x < right.center_x);
    assert!(with(|design| design.line_spacing = 2.0).height > usual.height);
    assert!(with(|design| design.rest_size = 0.5).height < usual.height);
    let spaced = with(|design| {
        design.align = TextAlign::Left;
        design.letter_spacing = 0.3;
    });
    assert!(spaced.width > left.width);
}

#[test]
fn a_chosen_color_reaches_the_picture_unchanged() {
    let mut stage = Stage::new();
    let gray = Shape {
        fill: Some([128; 3]),
        ..shape(ShapeKind::Rectangle)
    };
    let timeline = timeline(Content::Shape { shape: gray }, Graphic::default());
    let shown = luma(&stage.shown(&timeline, 0, None), 180, 320);
    assert!(shown.abs_diff(126) <= 2, "{shown}");
}

#[test]
fn every_shape_has_its_own_silhouette_and_outline() {
    let mut stage = Stage::new();
    let mut at = |own: Shape, places: [(usize, usize); 2]| {
        let timeline = timeline(Content::Shape { shape: own }, Graphic::default());
        let frame = stage.shown(&timeline, 0, None);
        places.map(|(x, y)| luma(&frame, x, y) > 40)
    };
    let (corner, center) = ((93, 233), (180, 320));
    assert_eq!(at(shape(ShapeKind::Rectangle), [corner, center]), [true; 2]);
    assert_eq!(
        at(shape(ShapeKind::Ellipse), [corner, center]),
        [false, true]
    );
    let rounded = Shape {
        roundness: 0.5,
        ..shape(ShapeKind::Rectangle)
    };
    assert_eq!(at(rounded, [corner, center]), [false, true]);
    let arrow = shape(ShapeKind::Arrow);
    assert_eq!(at(arrow, [(100, 250), (100, 320)]), [false, true]);
    let ring = Shape {
        fill: None,
        outline: Some(ShapeOutline {
            color: [255; 3],
            width: 0.05,
        }),
        ..shape(ShapeKind::Rectangle)
    };
    assert_eq!(at(ring, [corner, center]), [true, false]);
}

#[test]
fn a_progress_bar_fills_up_and_a_mask_cuts_a_shape() {
    let mut stage = Stage::new();
    let bar = Shape {
        width: 1.0,
        fills_up: true,
        ..shape(ShapeKind::Rectangle)
    };
    let filling = timeline(Content::Shape { shape: bar }, Graphic::default());
    for (at, lit) in [(100, false), (2200, true)] {
        let frame = stage.shown(&filling, at, None);
        assert_eq!(luma(&frame, 170, 320) > 40, lit);
        assert!(luma(&frame, 300, 320) < 20);
    }
    let whole = timeline(
        Content::Shape {
            shape: shape(ShapeKind::Rectangle),
        },
        Graphic::default(),
    );
    let half = MaskArea {
        shape: MaskShape::Rectangle,
        x: 0.0,
        y: 0.5,
        width: 1.0,
        height: 2.0,
        feather: 0.0,
        inverted: false,
    };
    let frame = stage.shown(&whole, 0, Some(half));
    assert!(luma(&frame, 130, 320) > 40 && luma(&frame, 230, 320) < 20);
}

fn changed(timeline: &Timeline, command: impl FnOnce(ClipId) -> EditCommand) -> Timeline {
    let (_, clip) = timeline.clips().next().unwrap();
    domain::apply(timeline, &[command(clip.id)], &AssetCatalog::new()).unwrap()
}

#[test]
fn a_shape_takes_effects_and_blend_modes() {
    let mut stage = Stage::new();
    let plain = timeline(
        Content::Shape {
            shape: shape(ShapeKind::Rectangle),
        },
        Graphic::default(),
    );
    let with = |kind, parameter, value| {
        let mut effect = Effect::new(kind);
        effect.values.insert(parameter, Animated::Fixed(value));
        changed(&plain, |clip| EditCommand::SetEffects {
            clip,
            effects: vec![effect],
        })
    };
    let blurred = with(EffectKind::GaussianBlur, EffectParameter::Amount, 20.0);
    let cropped = with(EffectKind::Crop, EffectParameter::Top, 50.0);
    let sharp = lit_rows(&stage.shown(&plain, 0, None)).len();
    let blurred = lit_rows(&stage.shown(&blurred, 0, None)).len();
    assert!(blurred > sharp, "{blurred} {sharp}");
    let cropped = lit_rows(&stage.shown(&cropped, 0, None)).len();
    assert!(cropped > 0 && cropped < sharp, "{cropped} {sharp}");
    let multiplied = changed(&plain, |clip| EditCommand::SetBlend {
        clip,
        blend: BlendMode::Multiply,
    });
    assert_eq!(lit_rows(&stage.shown(&multiplied, 0, None)).len(), 0);
}

fn title(text: &str) -> Content {
    Content::Title {
        title: Title {
            text: text.into(),
            style: StyleId::new("title"),
        },
    }
}

#[test]
fn credits_roll_from_below_to_above_and_titles_slide_in() {
    let mut stage = Stage::new();
    let credits = Graphic {
        rolls: true,
        ..Graphic::default()
    };
    let rolling = timeline(title("Dirección\nAna\nMúsica\nLuis"), credits);
    let mut rows = |timeline: &Timeline, at| lit_rows(&stage.shown(timeline, at, None));
    assert_eq!(rows(&rolling, 0), [0; 0]);
    let early = rows(&rolling, 1200);
    let late = rows(&rolling, 2800);
    assert!(early[0] > late[0] && late.last().unwrap() < early.last().unwrap());
    assert!(rows(&rolling, 3999).len() < 4);

    let slide = Graphic {
        entrance: Some(Motion {
            kind: MotionKind::SlideUp,
            duration: ms(1000),
        }),
        ..Graphic::default()
    };
    let sliding = timeline(title("Hola"), slide);
    assert_eq!(rows(&sliding, 0), [0; 0]);
    assert!(rows(&sliding, 600)[0] > rows(&sliding, 1500)[0]);
}

#[test]
fn a_countdown_draws_another_number_and_a_still_text_is_kept() {
    let count = Graphic {
        count: Some(Count {
            from: 3,
            to: 0,
            clock: false,
        }),
        ..Graphic::default()
    };
    let counting = timeline(title("{}"), count);
    let mut engine = TextEngine::default();
    let mut at = |millis| {
        let layers = layers_at(&counting, ms(millis));
        let usual = counting.text_style();
        engine.layer(&layers[0].source, usual, CANVAS).unwrap()
    };
    let (first, same, next) = (at(0), at(900), at(1100));
    assert!(Arc::ptr_eq(&first, &same));
    assert_ne!(first.pixels, next.pixels);
}

#[test]
fn captions_break_their_lines_at_the_chosen_number_of_letters() {
    let words: Vec<_> = ["uno", "dos", "tres", "seis"]
        .into_iter()
        .map(|text| domain::Word {
            text: text.into(),
            start: TimeCode::ZERO,
            end: ms(1000),
        })
        .collect();
    let height = |line_letters| {
        let design = TextStyle {
            line_letters,
            size: 0.5,
            ..TextStyle::default()
        };
        let written = Written {
            design: &design,
            reveal: Reveal::Everything,
        };
        let style = StyleId::new("block");
        let mut engine = TextEngine::default();
        engine
            .caption(&words, (&style, written), TimeCode::ZERO, CANVAS)
            .height
    };
    assert!(height(Some(9)) > height(None) * 3 / 2);
    assert_eq!(height(Some(40)), height(None));
}

#[cfg(windows)]
#[test]
fn an_emoji_is_drawn_in_color_with_the_font_of_the_system() {
    let image = drawn(&TextStyle::default(), "🎉", Reveal::Everything);
    let pixels = image.pixels.as_chunks::<4>().0;
    let is_colored = |[red, green, blue, _]: &&[u8; 4]| {
        red.max(green).max(blue).abs_diff(*red.min(green).min(blue)) > 60
    };
    assert!(pixels.iter().filter(is_colored).count() > 100);
}
