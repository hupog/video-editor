use crate::exporter::common::{flashing_source, ms, request};
use crate::mixer::tests::everything_heard;
use crate::painter::Painter;
use domain::{
    Animated, BlendMode, Canvas, Clip, ClipId, ColorAdjust, ColorStep, Content, Direction, Easing,
    EditCommand, Effect, EffectKind, ExportRequest, FrameRate, History, Keyframe, Mask, MaskShape,
    Motion, MotionKind, Pace, Placement, RatePoint, Revision, SequenceId, Shape, ShapeKind, Speed,
    StyleId, TimeCode, Timeline, Title, TrackId, TrackKind, Transition, TransitionKind, Word,
    apply,
};
use render::headless_gpu;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SIZE: (u32, u32) = (1080, 1920);

struct Montage {
    request: ExportRequest,
    timeline: Arc<Timeline>,
    inside: Vec<ClipId>,
    _folder: tempfile::TempDir,
}

fn edited(request: &ExportRequest, timeline: &Timeline, commands: &[EditCommand]) -> Timeline {
    let assets = request.assets.iter();
    let known = assets.map(|(id, asset)| (*id, asset.facts())).collect();
    apply(timeline, commands, &known).unwrap()
}

fn media(timeline: &Timeline, kind: TrackKind) -> Vec<Clip> {
    let clips = timeline.clips().filter(|(track, _)| track.kind == kind);
    clips.map(|(_, clip)| clip.clone()).collect()
}

fn arrow() -> Shape {
    Shape {
        kind: ShapeKind::Arrow,
        width: 0.6,
        height: 0.2,
        roundness: 0.0,
        fill: Some([40, 90, 200]),
        outline: None,
        fills_up: true,
    }
}

fn popping(mut clip: Clip) -> Clip {
    clip.graphic.entrance = Some(Motion {
        kind: MotionKind::Pop,
        duration: ms(600),
    });
    clip
}

fn montage() -> Montage {
    let folder = tempfile::TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 4);
    let cuts = [(1000, 2500), (0, 1200), (2500, 3400)];
    let request = request(&source, PathBuf::new(), &cuts);
    let add = |name: &str, kind| {
        let id = TrackId::generate();
        let command = EditCommand::AddTrack {
            id,
            kind,
            name: name.into(),
            index: usize::MAX,
        };
        (id, command)
    };
    let (layers, add_layers) = add("layers", TrackKind::Video);
    let (top, add_top) = add("top", TrackKind::Video);
    let (words, add_words) = add("words", TrackKind::Caption);
    let (music, add_music) = add("music", TrackKind::Audio);
    let title = |text: &str| Content::Title {
        title: Title {
            text: text.into(),
            style: StyleId::new("title"),
        },
    };
    let clip =
        |start, length, content| Clip::new(ClipId::generate(), ms(start), ms(length), content);
    let mut layer = clip(300, 2000, Content::Adjustment);
    layer.color.exposure = -0.7;
    layer.transform.opacity = Animated::Fixed(0.6);
    let mut inner_title = clip(2400, 800, title("Dentro"));
    inner_title.transform.y = Animated::Fixed(0.2);
    let mut outer_title = clip(2500, 600, title("Fuera"));
    outer_title.transform.y = Animated::Fixed(0.35);
    let arrow = clip(100, 2000, Content::Shape { shape: arrow() });
    let arrow = popping(arrow);
    inner_title.graphic.entrance = Some(Motion {
        kind: MotionKind::Typewriter,
        duration: ms(500),
    });
    let caption = Content::Caption {
        words: vec![Word {
            text: "hola".into(),
            start: TimeCode::ZERO,
            end: ms(3000),
        }],
        style: StyleId::new("block"),
    };
    let pictures = media(&request.timeline, TrackKind::Video);
    let sounds = media(&request.timeline, TrackKind::Audio);
    let mut background = sounds[0].clone();
    background.id = ClipId::generate();
    background.link = None;
    background.start = TimeCode::ZERO;
    background.duration = ms(2900);
    background.sound.duck_db = 14.0;
    background.sound.fade_in = ms(400);
    let inside = vec![
        pictures[1].id,
        pictures[2].id,
        layer.id,
        inner_title.id,
        arrow.id,
        background.id,
    ];
    let commands = [
        add_layers,
        add_top,
        add_words,
        add_music,
        EditCommand::AddClips {
            clips: vec![
                (layers, layer),
                (layers, inner_title),
                (top, arrow),
                (top, outer_title),
                (words, clip(100, 3000, caption)),
                (music, background),
            ],
            placement: Placement::Strict,
        },
        EditCommand::SetTransition {
            clip: pictures[2].id,
            transition: Some(Transition::new(TransitionKind::Dissolve, ms(400))),
        },
    ];
    let timeline = Arc::new(edited(&request, &request.timeline, &commands));
    Montage {
        request,
        timeline,
        inside,
        _folder: folder,
    }
}

impl Montage {
    fn nested(&self, clips: &[ClipId]) -> Timeline {
        let command = EditCommand::Nest {
            clips: clips.to_vec(),
            sequence: SequenceId::generate(),
        };
        edited(&self.request, &self.timeline, &[command])
    }

    fn everything(&self) -> Vec<ClipId> {
        self.timeline.clips().map(|(_, clip)| clip.id).collect()
    }

    fn sound(&self, timeline: &Timeline) -> Vec<[f32; 2]> {
        everything_heard(timeline, &self.request.assets)
    }

    fn assert_same(&self, changed: &Timeline, tolerance: u8) {
        let gpu = headless_gpu().unwrap();
        let mut painters = [(); 2].map(|()| Painter::new(gpu.clone(), SIZE, Path::new("")));
        let rate = self.timeline.canvas().frame_rate;
        let last = rate.nearest_frame(self.timeline.duration());
        for index in (0..last).step_by(5) {
            let time = rate.time_of_frame(index);
            let mut frame = |own: usize, timeline: &Timeline| {
                let assets = &self.request.assets;
                painters[own].render(timeline, assets, time).unwrap()
            };
            let (plain, nested) = (frame(0, &self.timeline), frame(1, changed));
            let pairs = plain.luma.iter().zip(&nested.luma);
            let worst = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= tolerance, "frame {index} differs by {worst}");
        }
        let (plain, nested) = (self.sound(&self.timeline), self.sound(changed));
        assert_eq!(plain.len(), nested.len());
        let pairs = plain.as_flattened().iter().zip(nested.as_flattened());
        let worst = pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 0.001, "the sound differs by {worst}");
    }
}

fn nested_clips(timeline: &Timeline, kind: TrackKind) -> Vec<ClipId> {
    let clips = media(timeline, kind).into_iter();
    clips
        .filter(|clip| matches!(clip.content, Content::Nested { .. }))
        .map(|clip| clip.id)
        .collect()
}

#[test]
fn an_unchanged_nested_clip_looks_and_sounds_like_its_clips() {
    let montage = montage();
    let nested = montage.nested(&montage.inside);
    montage.assert_same(&nested, 0);
    montage.assert_same(&nested.unnested(), 0);
    let split = EditCommand::Split {
        clip: nested_clips(&nested, TrackKind::Video)[0],
        at: ms(1200),
    };
    montage.assert_same(&edited(&montage.request, &nested, &[split]), 0);
}

#[test]
fn a_nested_clip_drawn_apart_keeps_its_picture_and_sound() {
    let montage = montage();
    let nested = montage.nested(&montage.everything());
    let sound = nested_clips(&nested, TrackKind::Audio)[0];
    let mut lowered = nested.clip(sound).unwrap().1.sound.clone();
    lowered.duck_db = 0.0001;
    let commands = [
        EditCommand::SetColor {
            clip: nested_clips(&nested, TrackKind::Video)[0],
            color: ColorAdjust {
                exposure: 0.000_01,
                ..ColorAdjust::default()
            },
        },
        EditCommand::SetSound {
            clip: sound,
            sound: lowered,
        },
    ];
    montage.assert_same(&edited(&montage.request, &nested, &commands), 2);
}

#[test]
fn two_levels_look_and_sound_the_same() {
    let montage = montage();
    let once = montage.nested(&montage.inside);
    let twice = EditCommand::Nest {
        clips: once.clips().map(|(_, clip)| clip.id).collect(),
        sequence: SequenceId::generate(),
    };
    montage.assert_same(&edited(&montage.request, &once, &[twice]), 0);
}

#[test]
fn a_dissolve_between_two_halves_shows_two_moments_of_the_same_sequence() {
    let montage = montage();
    let nested = montage.nested(&montage.everything());
    let clip = nested_clips(&nested, TrackKind::Video)[0];
    let split = EditCommand::Split { clip, at: ms(1500) };
    let halves = edited(&montage.request, &nested, &[split]);
    let right = nested_clips(&halves, TrackKind::Video)[1];
    let commands = [
        EditCommand::SetTransition {
            clip: right,
            transition: Some(Transition::new(TransitionKind::Dissolve, ms(400))),
        },
        EditCommand::SetTransform {
            clip: right,
            transform: domain::Transform {
                x: Animated::Fixed(0.25),
                ..domain::Transform::default()
            },
        },
    ];
    let faded = edited(&montage.request, &halves, &commands);
    let mut painter = Painter::new(headless_gpu().unwrap(), SIZE, Path::new(""));
    for millis in [1500, 1600, 1700, 1950] {
        painter
            .render(&faded, &montage.request.assets, ms(millis))
            .unwrap();
    }
    let layers = render::layers_at(&faded, ms(1600));
    let mut keys: Vec<_> = layers
        .iter()
        .flat_map(render::Layer::with_nested)
        .map(|layer| layer.clip)
        .collect();
    let count = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), count);
}

#[test]
fn a_faster_or_quieter_nested_clip_changes_as_a_whole() {
    let montage = montage();
    let nested = montage.nested(&montage.everything());
    let sound = nested_clips(&nested, TrackKind::Audio)[0];
    let plain = montage.sound(&montage.timeline);
    let mut quiet = nested.clip(sound).unwrap().1.sound.clone();
    quiet.gain_db = Animated::Fixed(-20.0);
    let lower = EditCommand::SetSound {
        clip: sound,
        sound: quiet,
    };
    let lowered = montage.sound(&edited(&montage.request, &nested, &[lower]));
    for (loud, low) in plain.iter().zip(&lowered).step_by(97) {
        assert!((loud[0] * 0.1 - low[0]).abs() < 0.03, "{loud:?} {low:?}");
    }
    let faster = EditCommand::SetSpeed {
        clip: nested_clips(&nested, TrackKind::Video)[0],
        speed: domain::Speed::new(2, 1).unwrap(),
        ripple: true,
    };
    let fast = edited(&montage.request, &nested, &[faster]);
    assert_eq!(fast.duration(), ms(1800));
    let fast = montage.sound(&fast);
    let loudness = |samples: &[[f32; 2]]| {
        let total: f32 = samples.iter().map(|sample| sample[0].abs()).sum();
        total / f32::from(u16::try_from(samples.len() / 1000).unwrap())
    };
    let (slow, fast) = (loudness(&plain), loudness(&fast));
    assert!((slow - fast).abs() < slow * 0.2, "{slow} {fast}");
}

#[test]
fn effects_blend_modes_and_transitions_look_the_same_inside_a_nested_clip() {
    let mut montage = montage();
    let pictures = media(&montage.timeline, TrackKind::Video);
    let joined = pictures.iter().find(|clip| clip.transition_in.is_some());
    let layer = pictures
        .iter()
        .find(|clip| clip.content == Content::Adjustment);
    let shape = pictures
        .iter()
        .find(|clip| matches!(clip.content, Content::Shape { .. }));
    let (joined, layer) = (joined.unwrap().id, layer.unwrap().id);
    let shape = shape.unwrap().id;
    let effects = |kinds: &[EffectKind]| kinds.iter().copied().map(Effect::new).collect();
    let commands = [
        EditCommand::SetTransition {
            clip: joined,
            transition: Some(Transition::new(TransitionKind::WhipPan, ms(400))),
        },
        EditCommand::SetEffects {
            clip: joined,
            effects: effects(&[
                EffectKind::BackgroundFill,
                EffectKind::Glow,
                EffectKind::Shake,
            ]),
        },
        EditCommand::SetEffects {
            clip: layer,
            effects: effects(&[EffectKind::Vignette, EffectKind::Grain]),
        },
        EditCommand::SetBlend {
            clip: joined,
            blend: BlendMode::Screen,
        },
        EditCommand::SetTransition {
            clip: shape,
            transition: Some(Transition::new(TransitionKind::WipeLeft, ms(500))),
        },
        EditCommand::SetEffects {
            clip: shape,
            effects: effects(&[EffectKind::Glow, EffectKind::DropShadow]),
        },
        EditCommand::SetBlend {
            clip: shape,
            blend: BlendMode::Difference,
        },
    ];
    montage.timeline = Arc::new(edited(&montage.request, &montage.timeline, &commands));
    montage.assert_same(&montage.nested(&montage.inside), 0);
    montage.assert_same(&montage.nested(&montage.everything()), 0);
}

fn paced(montage: &Montage) -> Timeline {
    let pictures = media(&montage.timeline, TrackKind::Video);
    let clip = |start| {
        pictures
            .iter()
            .find(|clip| clip.start == ms(start))
            .unwrap()
    };
    let (slowed, turned) = (clip(1500), clip(2700));
    let point = |at, rate| RatePoint {
        at: ms(at),
        rate,
        easing: Easing::Smooth,
    };
    let ramp = Pace {
        ramp: slowed.ramped(&[point(0, 1.6), point(700, 0.6)]),
        keep_pitch: true,
        ..Pace::default()
    };
    let pace = |clip: &Clip, pace| EditCommand::SetPace {
        clip: clip.id,
        speed: Speed::NORMAL,
        pace,
        ripple: true,
    };
    let canvas = Canvas {
        frame_rate: FrameRate::new(24_000, 1001).unwrap(),
        ..*montage.timeline.canvas()
    };
    let mut mask = Mask {
        shape: MaskShape::Ellipse,
        x: Animated::Fixed(0.4),
        y: Animated::Fixed(0.5),
        width: Animated::Fixed(0.7),
        height: Animated::Fixed(0.6),
        feather: 0.2,
        inverted: false,
        follows: false,
    };
    mask.x = Animated::Keyframes(vec![
        Keyframe {
            at: ms(100),
            value: 0.2,
            easing: Easing::EaseOut,
        },
        Keyframe {
            at: ms(800),
            value: 0.8,
            easing: Easing::Linear,
        },
    ]);
    let commands = [
        EditCommand::SetCanvas { canvas },
        EditCommand::SetMask {
            clip: turned.id,
            mask: Some(mask),
        },
        EditCommand::SetEffects {
            clip: slowed.id,
            effects: vec![
                Effect::new(EffectKind::Glow),
                Effect::new(EffectKind::Shake),
            ],
        },
        pace(turned, turned.paced(Direction::Backward)),
        pace(slowed, ramp),
        EditCommand::SplitAll { at: ms(2003) },
    ];
    edited(&montage.request, &montage.timeline, &commands)
}

#[test]
fn speeds_masks_effects_and_a_film_frame_rate_work_together_inside_a_nested_clip() {
    let mut montage = montage();
    let before = Timeline::clone(&montage.timeline);
    let changed = paced(&montage);
    let mut history = History::new(before.clone(), Revision(0));
    let restore = |timeline: &Timeline| EditCommand::Restore {
        timeline: Box::new(timeline.clone()),
    };
    let known = montage.request.assets.iter();
    let known = known.map(|(id, asset)| (*id, asset.facts())).collect();
    history.apply(&[restore(&changed)], &known).unwrap();
    montage.timeline = Arc::new(changed);
    let nested = montage.nested(&montage.everything());
    montage.assert_same(&nested, 0);
    montage.assert_same(&nested.unnested(), 0);
    history.apply(&[restore(&nested)], &known).unwrap();
    assert!(history.undo() && history.undo());
    assert_eq!(**history.timeline(), before);
}

#[test]
fn color_steps_look_the_same_inside_a_nested_clip() {
    let mut montage = montage();
    let pictures = media(&montage.timeline, TrackKind::Video);
    let steps = |clip: &Clip| {
        let mut masked = ColorStep::named("mask");
        masked.exposure = 0.6;
        masked.mask = Some(Mask {
            shape: MaskShape::Ellipse,
            x: Animated::Fixed(0.4),
            y: Animated::Fixed(0.3),
            width: Animated::Fixed(0.5),
            height: Animated::Fixed(0.4),
            feather: 0.3,
            inverted: false,
            follows: false,
        });
        let mut curved = ColorStep::named("curve");
        curved.curves.light = vec![[0.0, 0.2], [1.0, 0.8]];
        curved.midtone_tint = [0.1, 0.0, -0.1];
        EditCommand::SetColorSteps {
            clip: clip.id,
            steps: vec![masked, curved],
        }
    };
    let commands: Vec<_> = pictures.iter().map(steps).collect();
    montage.timeline = Arc::new(edited(&montage.request, &montage.timeline, &commands));
    montage.assert_same(&montage.nested(&montage.inside), 0);
    montage.assert_same(&montage.nested(&montage.everything()), 0);
}
