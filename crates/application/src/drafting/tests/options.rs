use super::*;
use crate::drafting::options::Following;
use contracts::options;

const BUDGET: usize = 16_200;

const BY_HAND: &[(&str, &str)] = &[
    ("clip.cut", "removing and moving clips do the same"),
    ("clip.copy", "duplicating does the same"),
    ("clip.paste", "duplicating does the same"),
    ("clip.paste-insert", "duplicating does the same"),
    ("edit.select-from", "refs choose the clips"),
    ("edit.select-tool", "it is a pointer"),
    ("edit.blade", "it is a pointer"),
    ("edit.snap", "it is a pointer"),
    ("edit.undo", "a whole request is undone in one step"),
    ("edit.redo", "a whole request is undone in one step"),
    (
        "export.platform",
        "exporting writes files, so a person starts it",
    ),
    ("edit.three-point", "add_clip takes both ends of the source"),
    ("edit.match-frame", "it moves the screen to the source"),
    ("edit.find-use", "it moves the screen to the edit"),
    ("timeline.marks", "the times of a request do the same"),
    ("timeline.marker-list", "it is a list on screen"),
    ("timeline.versions", "a person saves and opens versions"),
    ("timeline.limit-change", "a person sets the limit of the AI"),
    (
        "export.format",
        "exporting writes files, so a person starts it",
    ),
    (
        "export.quality",
        "exporting writes files, so a person starts it",
    ),
    (
        "export.range",
        "exporting writes files, so a person starts it",
    ),
    (
        "export.edit",
        "exporting writes files, so a person starts it",
    ),
    (
        "timeline.import-edit",
        "a person chooses the file and its folders",
    ),
    ("export.rating", "the opinion belongs to the person"),
    ("export.post", "it has its own request to the AI"),
    ("title.caption-list", "set_captions changes the texts"),
    ("title.import-subtitles", "a person chooses the file"),
    ("export.subtitles", "a person chooses the file"),
    ("color.scopes", "it only measures the picture on screen"),
    ("track.meters", "they only measure the sound on screen"),
    ("color.compare", "it only changes what the viewer shows"),
];

const USED_WITH: &[(&str, &[&str])] = &[
    (
        "adjust_clips",
        &[
            "clip.position",
            "clip.scale",
            "clip.rotation",
            "clip.opacity",
            "clip.keyframes",
            "speed.constant",
            "effect.vignette",
            "effect.pixelate",
            "effect.chroma",
            "color.exposure",
            "color.contrast",
            "color.saturation",
            "color.temperature",
            "color.tones",
            "color.wheels",
            "color.curve",
            "color.lut",
            "color.steps",
            "color.curves",
            "color.hue-curves",
            "color.tone",
            "color.balance",
            "color.match",
            "color.looks",
            "color.camera",
            "sound.gain",
            "sound.fades",
            "sound.duck",
            "effect.move-zoom-in",
            "effect.move-zoom-out",
            "effect.move-punch-in",
            "effect.move-jolt",
            "effect.move-enter-left",
            "effect.move-enter-right",
            "effect.move-enter-top",
            "effect.move-enter-bottom",
            "effect.move-leave-left",
            "effect.move-leave-right",
            "effect.move-leave-top",
            "effect.move-leave-bottom",
            "effect.blend",
            "effect.presets",
            "sound.equalizer",
            "sound.compressor",
            "sound.noise-gate",
            "sound.de-esser",
            "sound.reverb",
            "sound.pan",
            "track.sound-effects",
            "effect.stabilise",
        ],
    ),
    ("set_mask", &["effect.mask", "effect.mask-face"]),
    ("set_sound", &["sound.clean-voice"]),
    (
        "set_transition",
        &[
            "transition.start",
            "transition.dissolve",
            "transition.through-black",
            "transition.push-left",
            "transition.push-right",
            "transition.push-up",
            "transition.push-down",
            "transition.slide-left",
            "transition.slide-right",
            "transition.slide-up",
            "transition.slide-down",
            "transition.wipe-left",
            "transition.wipe-right",
            "transition.wipe-up",
            "transition.wipe-down",
            "transition.iris",
            "transition.zoom",
            "transition.spin",
            "transition.whip-pan",
            "transition.glitch",
            "transition.flash",
            "transition.blur",
            "transition.light-dissolve",
        ],
    ),
    (
        "set_effect",
        &[
            "effect.curve",
            "effect.background-fill",
            "effect.blur",
            "effect.directional-blur",
            "effect.zoom-blur",
            "effect.sharpen",
            "effect.glow",
            "effect.shaped-vignette",
            "effect.grain",
            "effect.chromatic-aberration",
            "effect.glitch",
            "effect.mirror",
            "effect.tile",
            "effect.crop",
            "effect.rounded-corners",
            "effect.border",
            "effect.shadow",
            "effect.shake",
            "effect.light-leak",
            "effect.flash",
            "effect.duotone",
            "effect.outline",
        ],
    ),
    (
        "set_text_design",
        &[
            "title.design",
            "title.font",
            "title.own-design",
            "title.outline",
            "title.shadow",
            "title.background",
            "title.layout",
            "title.motion",
            "title.caption-limits",
        ],
    ),
    ("use_brand_template", &["title.brand-template"]),
    ("set_brand", &["timeline.brand"]),
    ("cut_on_beat", &["edit.cut-on-beat"]),
    ("remove_pauses", &["edit.remove-pauses"]),
    ("set_caption_style", &["title.caption-style"]),
    ("add_title", &["title.add"]),
    ("remove_clip", &["clip.ripple-delete"]),
    (
        "set_playback",
        &[
            "speed.backwards",
            "speed.ramp",
            "speed.fit",
            "speed.keep-pitch",
        ],
    ),
    ("replace_media", &["edit.replace"]),
    (
        "copy_settings",
        &["clip.paste-attributes", "clip.clear-attributes"],
    ),
    ("trim_clip", &["edit.trim-start", "edit.trim-end"]),
    ("nest_clips", &["clip.nest"]),
    ("open_nested", &["clip.open-nested"]),
    ("unnest_clip", &["clip.unnest"]),
    (
        "arrange",
        &[
            "clip.duplicate",
            "clip.delete",
            "clip.disable",
            "clip.link",
            "clip.follow-face",
            "edit.split",
            "edit.split-all",
            "edit.close-gap",
            "title.text",
            "title.captions",
            "timeline.marker",
            "clip.group",
            "clip.name",
            "clip.tint",
            "edit.close-all-gaps",
            "edit.lift",
            "edit.extract",
            "edit.scenes",
            "speed.freeze",
            "timeline.adjustment",
            "title.shape",
            "title.lower-third",
            "title.credits",
            "title.counter",
            "title.progress-bar",
            "title.sticker",
            "timeline.format",
            "timeline.canvas",
            "track.add-video",
            "track.add-audio",
        ],
    ),
    (
        "set_track",
        &[
            "sound.mixer",
            "track.delete",
            "track.lock",
            "track.mute",
            "track.solo",
            "track.hide",
        ],
    ),
];

#[test]
fn every_option_of_the_catalogue_has_a_tool_or_a_reason_not_to() {
    let tools: Vec<_> = tools(&kit()).into_iter().map(|tool| tool.name).collect();
    for (tool, _) in USED_WITH {
        assert!(tools.contains(&(*tool).to_owned()), "{tool}");
    }
    let covered = USED_WITH.iter().flat_map(|(_, ids)| *ids);
    let covered: Vec<_> = covered.chain(BY_HAND.iter().map(|(id, _)| id)).collect();
    for option in options() {
        let id = option.id;
        let times = covered.iter().filter(|known| ***known == id).count();
        assert_eq!(times, 1, "{id} needs an AI tool in this table");
    }
}

#[test]
fn the_tool_definitions_stay_short_for_a_small_model() {
    let size = |tools: Vec<ToolSpec>| -> usize {
        tools
            .iter()
            .map(|tool| {
                tool.name.len() + tool.description.len() + tool.input_schema.to_string().len()
            })
            .sum()
    };
    let (all, before) = (size(tools(&kit())), size(tools(&BrandKit::default())));
    println!("tool definitions: {before} characters, {all} with a brand");
    assert!(all < BUDGET, "{all} characters");
}

fn two_clips() -> Drafting {
    let mut draft = drafting_on(&base(), AssetId::generate(), None);
    add(&mut draft, "c1", 0, 3000);
    add(&mut draft, "c2", 10_000, 13_000);
    draft
}

fn call(draft: &mut Drafting, tool: &str, input: &Value) -> String {
    draft
        .call(tool, input)
        .unwrap_or_else(|error| panic!("{input}: {error}"))
}

#[test]
fn one_call_changes_the_look_color_speed_and_sound_of_a_clip() {
    let mut draft = two_clips();
    let input = json!({"refs": ["c1"], "changes": [
        {"property": "rotation", "value": [10]},
        {"property": "exposure", "value": [0.5]},
        {"property": "remove_green", "value": [40]},
        {"property": "shadow_tint", "value": [0, 0, 20]},
        {"property": "curve", "value": [0, 5, 0, 0, -5]},
        {"property": "speed", "value": [200]},
        {"property": "sound_fade_out_ms", "value": [500]},
        {"property": "lower_under_speech_db", "value": [12]},
    ]});
    let status = call(&mut draft, "adjust_clips", &input);
    assert!(status.contains("total duration 4.5s"), "{status}");
    let clip = draft.find("c1").unwrap();
    assert_eq!(clip.transform.rotation, Animated::Fixed(10.0));
    assert_eq!(clip.color.key, domain::KeyScreen::Green);
    assert_eq!(clip.color.shadow_tint, [0.0, 0.0, 0.2]);
    assert_eq!(clip.color.curve, [0.0, 0.05, 0.0, 0.0, -0.05]);
    let sound = &draft.timeline.track(draft.sound).unwrap().clips[0].sound;
    assert_eq!((sound.fade_out, sound.duck_db), (ms(500), 12.0));
}

#[test]
fn a_property_moves_between_two_moments_and_can_be_fixed_again() {
    let mut draft = two_clips();
    let input = json!({"refs": ["c1"], "changes": [
        {"property": "opacity", "value": [0], "at_ms": 0},
        {"property": "opacity", "value": [100], "at_ms": 2000},
    ]});
    call(&mut draft, "adjust_clips", &input);
    let opacity = draft.find("c1").unwrap().transform.opacity;
    assert!((opacity.sample(ms(1000)) - 0.5).abs() < 1e-3);
    let input = json!({"refs": ["c1"], "changes": [{"property": "opacity", "value": [0]}]});
    call(&mut draft, "adjust_clips", &input);
    let opacity = draft.find("c1").unwrap().transform.opacity;
    assert_eq!(opacity, Animated::Fixed(0.0));
}

#[test]
fn wrong_values_change_nothing_and_say_the_range() {
    let mut draft = two_clips();
    let before = draft.timeline.clone();
    for (change, reason) in [
        (json!({"property": "scale", "value": [900]}), "10 to 400"),
        (json!({"property": "curve", "value": [1]}), "send 5 numbers"),
        (
            json!({"property": "speed", "value": [50], "at_ms": 5}),
            "cannot be animated",
        ),
        (json!({"property": "lut_strength", "value": [5]}), "no LUT"),
    ] {
        let valid = json!({"property": "exposure", "value": [1]});
        let input = json!({"refs": ["c1"], "changes": [valid, change]});
        let error = draft.call("adjust_clips", &input).unwrap_err();
        assert!(error.contains(reason), "{error}");
        assert_eq!(draft.timeline, before);
    }
}

#[test]
fn an_adjustment_layer_is_added_named_colored_moved_and_masked() {
    let mut draft = two_clips();
    let input = json!({"action": "add_adjustment_layer", "at_ms": 0, "until_ms": 3000});
    let shown = call(&mut draft, "arrange", &input);
    assert!(shown.contains("x1: adjustment layer"), "{shown}");
    let input = json!({"refs": ["x1"], "changes": [{"property": "pixelate", "value": [80]}]});
    call(&mut draft, "adjust_clips", &input);
    let input = json!({"action": "move_to", "refs": ["x1"], "at_ms": 1000, "until_ms": 5000});
    let shown = call(&mut draft, "arrange", &input);
    assert!(shown.contains("shown at 1000-5000 ms"), "{shown}");
    let input =
        json!({"ref": "x1", "shape": "ellipse", "area": [50, 40, 30, 30, 5], "follow_face": true});
    call(&mut draft, "set_mask", &input);
    let layer = draft.target("x1").unwrap();
    assert!(layer.mask.is_some() && layer.color.pixelate > 0.7);
    assert_eq!(draft.followed()[0].following, Following::Mask);
}

#[test]
fn clips_are_split_duplicated_disabled_and_removed() {
    let mut draft = two_clips();
    let split = json!({"action": "split", "refs": ["c1"], "at_ms": 1000});
    let shown = call(&mut draft, "arrange", &split);
    assert!(shown.starts_with("ok, order: c1 c3 c2"), "{shown}");
    let copy = json!({"action": "duplicate", "refs": ["c1"]});
    let shown = call(&mut draft, "arrange", &copy);
    assert!(shown.starts_with("ok, order: c1 c4 c3 c2"), "{shown}");
    let off = json!({"action": "disable", "refs": ["c4"]});
    call(&mut draft, "arrange", &off);
    let hidden = draft.timeline.clips().filter(|(_, clip)| clip.disabled);
    assert_eq!(hidden.count(), 2);
    let gap = json!({"action": "remove_leaving_gap", "refs": ["c4"]});
    call(&mut draft, "arrange", &gap);
    let close = json!({"action": "close_gap", "at_ms": 1500});
    let shown = call(&mut draft, "arrange", &close);
    assert!(shown.contains("total duration 6.0s"), "{shown}");
}

#[test]
fn tracks_markers_and_format_change_for_the_whole_video() {
    let mut draft = two_clips();
    let mark = json!({"action": "add_marker", "at_ms": 1000, "text": "Aquí"});
    call(&mut draft, "arrange", &mark);
    assert_eq!(draft.timeline.markers()[0].label, "Aquí");
    let unmark = json!({"action": "remove_marker", "at_ms": 1200});
    call(&mut draft, "arrange", &unmark);
    assert_eq!(draft.timeline.markers(), []);
    call(&mut draft, "arrange", &json!({"action": "format_square"}));
    assert_eq!(draft.timeline.canvas().height, 1080);
    let wide = json!({"action": "set_canvas", "text": "1920x804@23.976"});
    call(&mut draft, "arrange", &wide);
    let canvas = *draft.timeline.canvas();
    assert_eq!((canvas.width, canvas.height), (1920, 804));
    assert_eq!(canvas.frame_rate.num(), 24_000);
    call(
        &mut draft,
        "arrange",
        &json!({"action": "set_canvas", "text": "@25"}),
    );
    let canvas = *draft.timeline.canvas();
    assert_eq!((canvas.width, canvas.frame_rate.num()), (1920, 25));
    for wrong in ["1921x804", "0x0", "wide", "1920x804@7"] {
        let input = json!({"action": "set_canvas", "text": wrong});
        assert!(draft.call("arrange", &input).is_err(), "{wrong}");
    }
    let sound = draft.timeline.tracks().iter();
    let number = 1 + sound
        .take_while(|track| track.kind != TrackKind::Audio)
        .count();
    let quiet = json!({"track": format!("t{number}"), "volume_db": -10, "solo": true});
    let shown = call(&mut draft, "set_track", &quiet);
    assert!(shown.contains("(solo)"), "{shown}");
    let main = json!({"track": "t1", "remove": true});
    assert!(draft.call("set_track", &main).is_err());
}

#[test]
fn a_nested_clip_is_changed_from_inside_and_the_format_from_anywhere() {
    let mut draft = two_clips();
    let nest = json!({"refs": ["c1", "c2"], "ref": "n1"});
    call(&mut draft, "nest_clips", &nest);
    call(&mut draft, "open_nested", &json!({"ref": "n1"}));
    let input = json!({"refs": ["c1"], "changes": [{"property": "contrast", "value": [150]}]});
    call(&mut draft, "adjust_clips", &input);
    let follow = json!({"action": "follow_face", "refs": ["c1"]});
    call(&mut draft, "arrange", &follow);
    let asked = draft.followed()[0];
    let inside = draft.seen_from(asked.scope);
    let contrast = inside.clip(asked.clip).unwrap().1.color.contrast;
    assert!((contrast - 1.5).abs() < 1e-6);
    call(
        &mut draft,
        "arrange",
        &json!({"action": "format_horizontal"}),
    );
    assert_eq!(draft.project.canvas().width, 1920);
}

#[test]
fn finishing_is_always_the_last_tool() {
    for kit in [BrandKit::default(), kit()] {
        let names: Vec<_> = tools(&kit).into_iter().map(|tool| tool.name).collect();
        assert_eq!(names.last().map(String::as_str), Some("finish_draft"));
        let finishes = names.iter().filter(|name| *name == "finish_draft");
        assert_eq!(finishes.count(), 1);
    }
}

#[test]
fn the_font_of_the_brand_is_chosen_by_name_and_removed() {
    let mut brand = kit();
    let file = format!("{}.ttf", "a".repeat(64));
    brand.fonts.push(domain::BrandFile {
        name: "Titulares".into(),
        file: file.clone(),
    });
    let mut draft = two_clips().with_brand(brand).unwrap();
    assert!(draft.describe_brand().contains("font \"Titulares\""));
    call(&mut draft, "set_text_design", &json!({"font": "titulares"}));
    let font = draft.timeline.text_style().font.clone().unwrap();
    assert_eq!(font.file, file);
    let wrong = json!({"font": "Otra"});
    assert!(draft.call("set_text_design", &wrong).is_err());
    call(&mut draft, "set_text_design", &json!({"font": "default"}));
    assert_eq!(draft.timeline.text_style().font, None);
}

#[test]
fn a_look_an_effect_and_its_pace_reach_titles_and_layers_too() {
    let mut draft = two_clips();
    let layer = json!({"action": "add_adjustment_layer", "at_ms": 0, "until_ms": 3000});
    call(&mut draft, "arrange", &layer);
    let glow = json!({"ref": "x1", "effect": "glow"});
    call(&mut draft, "set_effect", &glow);
    assert!(draft.describe_others().contains("effect: glow"));
    let input = json!({"refs": ["c1"], "blend": "screen", "curve": "ease_out", "changes": [
        {"property": "scale", "value": [100], "at_ms": 0},
        {"property": "scale", "value": [200], "at_ms": 1000},
    ]});
    call(&mut draft, "adjust_clips", &input);
    let clip = draft.find("c1").unwrap();
    assert_eq!(clip.blend, domain::BlendMode::Screen);
    assert!(clip.transform.scale.sample(ms(500)) > 1.55);
    let unknown = json!({"refs": ["c1"], "blend": "add", "saved_effects": "Mío"});
    assert!(draft.call("adjust_clips", &unknown).is_err());
    assert_eq!(draft.find("c1").unwrap().blend, domain::BlendMode::Screen);
    let half = json!({"ref": "c1", "effect": "glow", "values": [
        {"name": "size", "value": 5, "at_ms": 0},
        {"name": "size", "value": 50},
    ]});
    assert!(draft.call("set_effect", &half).is_err());
}

#[test]
fn sound_effects_reach_a_clip_and_a_whole_track_and_can_be_read_back() {
    let mut draft = two_clips();
    let input = json!({"refs": ["c1"], "changes": [
        {"property": "equalizer", "value": [90, 20000, 250, -3, 1]},
        {"property": "compressor", "value": [-20, 3, 4]},
        {"property": "noise_gate", "value": [-45]},
        {"property": "de_esser", "value": [8]},
        {"property": "reverb", "value": [20, 1.2]},
        {"property": "pan", "value": [-30]},
    ]});
    call(&mut draft, "adjust_clips", &input);
    let told = draft.describe_timeline();
    let wanted = "sound: equalizer 90 20000 250 -3 1 noise_gate -45 de_esser 8 compressor -20 3 4 reverb 20 1.2 pan -30";
    assert!(told.contains(wanted), "{told}");
    let tracks = draft.timeline.tracks().iter();
    let number = 1 + tracks
        .take_while(|track| track.kind != TrackKind::Audio)
        .count();
    let track = format!("t{number}");
    let input = json!({"refs": [track], "changes": [
        {"property": "compressor", "value": [-18, 2, 3]},
        {"property": "pan", "value": [10]},
    ]});
    call(&mut draft, "adjust_clips", &input);
    let quieter = json!({"track": track, "volume_db": -6});
    let shown = call(&mut draft, "set_track", &quieter);
    assert!(shown.contains("compressor -18 2 3 pan 10"), "{shown}");
    let off = json!({"refs": ["c1"], "changes": [
        {"property": "reverb", "value": []},
        {"property": "pan", "value": []},
    ]});
    call(&mut draft, "adjust_clips", &off);
    let effects = draft.timeline.track(draft.sound).unwrap().clips[0]
        .sound
        .effects;
    assert!(effects.reverb.is_none() && effects.pan.abs() <= 0.0);
    assert!(effects.compressor.is_some());
    for (name, change) in [
        ("c1", json!({"property": "pan", "value": [300]})),
        (
            "c1",
            json!({"property": "equalizer", "value": [90, 20000, 250]}),
        ),
        ("c1", json!({"property": "compressor", "value": [-20]})),
        ("t1", json!({"property": "pan", "value": [10]})),
        (
            track.as_str(),
            json!({"property": "exposure", "value": [1]}),
        ),
    ] {
        let input = json!({"refs": [name], "changes": [change]});
        assert!(draft.call("adjust_clips", &input).is_err(), "{input}");
    }
}

#[test]
fn shapes_and_ready_made_graphics_are_added_and_restyled_alone() {
    let mut draft = two_clips();
    let arrow = json!({"action": "add_arrow", "at_ms": 0, "until_ms": 2000});
    call(&mut draft, "arrange", &arrow);
    let third = json!({"action": "add_lower_third", "at_ms": 0, "text": "Ana\nDirectora"});
    let shown = call(&mut draft, "arrange", &third);
    assert!(shown.contains("x1: shape Arrow"), "{shown}");
    call(
        &mut draft,
        "arrange",
        &json!({"action": "add_counter", "at_ms": 4000, "text": "5 1"}),
    );
    call(
        &mut draft,
        "arrange",
        &json!({"action": "add_progress_bar"}),
    );
    let input = json!({
        "refs": ["x1", "x2"], "text_color": "#0000FF", "outline_color": "#FF0000",
        "entrance": "pop", "exit": "fade",
    });
    call(&mut draft, "set_text_design", &input);
    let (shape, title) = (draft.target("x1").unwrap(), draft.target("x2").unwrap());
    let Content::Shape { shape: own } = &shape.content else {
        panic!("x1 must be a shape");
    };
    assert_eq!(
        (own.fill, own.outline.unwrap().color),
        (Some([0, 0, 255]), [255, 0, 0])
    );
    assert!(shape.graphic.entrance.is_some() && shape.graphic.exit.is_some());
    let design = title.graphic.design.unwrap();
    assert_eq!((design.fill, design.rest_size), ([0, 0, 255], 0.6));
    assert_eq!(draft.timeline.text_style(), &domain::TextStyle::default());
    let wrong = json!({"action": "add_counter", "at_ms": 0, "text": "mucho"});
    assert!(draft.call("arrange", &wrong).is_err());
}

#[test]
fn a_shape_takes_effects_blend_modes_transitions_and_ready_made_moves() {
    let mut draft = two_clips();
    let arrow = json!({"action": "add_arrow", "at_ms": 0, "until_ms": 2000});
    call(&mut draft, "arrange", &arrow);
    let glow = json!({"ref": "x1", "effect": "glow"});
    call(&mut draft, "set_effect", &glow);
    let input = json!({"refs": ["x1"], "blend": "screen", "movement": "enter_left"});
    call(&mut draft, "adjust_clips", &input);
    let iris = json!({"ref": "x1", "style": "iris"});
    call(&mut draft, "set_transition", &iris);
    let shape = draft.target("x1").unwrap();
    assert_eq!(shape.effects[0].kind, domain::EffectKind::Glow);
    assert_eq!(shape.blend, domain::BlendMode::Screen);
    assert!(shape.transform.x.sample(TimeCode::ZERO) < -0.5);
    assert_eq!(
        shape.transition_in.unwrap().kind,
        domain::TransitionKind::Iris
    );
}

#[test]
fn every_caption_moves_and_gets_shorter_with_one_call() {
    let mut draft = two_clips();
    let before = draft.captions_in_order().len();
    assert!(before > 0);
    let input =
        json!({"entrance": "word_by_word", "background_color": "#102030", "line_letters": 8});
    call(&mut draft, "set_text_design", &input);
    let style = draft.timeline.text_style();
    assert_eq!(style.line_letters, Some(8));
    assert_eq!(style.background.unwrap().color, [16, 32, 48]);
    let moves = |clip: &&Clip| clip.graphic.entrance.is_some();
    assert!(draft.captions_in_order().iter().all(moves));
}

#[test]
fn a_counter_between_impossible_numbers_is_refused() {
    let mut draft = two_clips();
    for text in ["2147483647 -2147483648", "-2147483648 2147483647"] {
        let request = json!({"action": "add_counter", "at_ms": 0, "text": text});
        assert!(draft.call("arrange", &request).is_err(), "{text}");
    }
}

#[test]
fn a_marker_outside_the_longest_edit_is_refused() {
    let mut draft = two_clips();
    for at in [i64::MIN, -1000, 86_401_000, i64::MAX] {
        let request = json!({"action": "add_marker", "at_ms": at, "text": "Idea"});
        assert!(draft.call("arrange", &request).is_err(), "{at}");
    }
    call(
        &mut draft,
        "arrange",
        &json!({"action": "add_marker", "at_ms": 0, "text": "Idea"}),
    );
}

#[test]
fn impossible_moments_never_break_the_edit() {
    let extremes = [i64::MIN, -1, 0, 1000, i64::MAX];
    for (action, from) in ["freeze", "lift", "extract", "split"]
        .into_iter()
        .flat_map(|action| extremes.map(|from| (action, from)))
    {
        for until in extremes {
            let mut draft = two_clips();
            let request =
                json!({"action": action, "refs": ["c1"], "at_ms": from, "until_ms": until});
            let _ = draft.call("arrange", &request);
            assert!(
                draft.timeline().clips().all(|(_, clip)| {
                    !clip.start.is_negative() && clip.duration > TimeCode::ZERO
                })
            );
        }
    }
    let mut draft = two_clips();
    for request in [
        json!({"ref": "c1", "duration_ms": i64::MAX}),
        json!({"ref": "c1", "duration_ms": i64::MIN}),
        json!({"ref": "c1", "ramp": [{"at_ms": i64::MIN, "percent": 100}]}),
        json!({"ref": "c1", "ramp": [{"at_ms": 0, "percent": 0}]}),
    ] {
        assert!(draft.call("set_playback", &request).is_err(), "{request}");
    }
}

#[test]
fn a_picture_of_the_project_becomes_a_sticker_that_moves_and_has_an_outline() {
    let (video, picture) = (AssetId::generate(), AssetId::generate());
    let facts = |duration| AssetFacts {
        duration,
        has_video: true,
        has_audio: duration.is_some(),
    };
    let source = |name: &str, duration, analysis| Source {
        name: name.into(),
        duration,
        has_audio: duration.is_some(),
        analysis,
    };
    let length = Some(ms(60_000));
    let sources = vec![
        (video, source("talk.mp4", length, Some(analysis()))),
        (picture, source("cat.png", None, None)),
    ];
    let catalog = AssetCatalog::from([(video, facts(length)), (picture, facts(None))]);
    let asset = domain::Asset {
        id: picture,
        path: "cat.png".into(),
        content_hash: "cat".into(),
        info: domain::MediaInfo {
            kind: domain::MediaKind::Image,
            duration: None,
            width: 400,
            height: 400,
            rotation_degrees: 0,
            frame_rate: None,
            has_audio: false,
            is_hdr: false,
        },
    };
    let library = crate::drafting::options::Library {
        transcripts: crate::manual::Transcripts::new(),
        assets: vec![asset],
    };
    let mut draft = Drafting::new(&base(), None, Arc::new(catalog), sources, Some(&brief()))
        .unwrap()
        .with_library(library);
    add(&mut draft, "c1", 0, 3000);
    let place =
        |text: &str| json!({"action": "add_sticker", "text": text, "at_ms": 500, "until_ms": 2500});
    call(&mut draft, "arrange", &place("a2"));
    let is_sticker = |clip: &&Clip| matches!(clip.content, Content::Asset { asset_id, .. } if asset_id == picture);
    let sticker = |draft: &Drafting| {
        let clips: Vec<_> = draft.timeline.clips().map(|(_, clip)| clip).collect();
        clips.into_iter().find(is_sticker).cloned().unwrap()
    };
    let placed = sticker(&draft);
    assert_eq!((placed.start, placed.end()), (ms(500), ms(2500)));
    let shown = draft.describe_timeline();
    assert!(shown.contains("x1"), "{shown}");
    let outline = json!({"ref": "x1", "effect": "outline"});
    call(&mut draft, "set_effect", &outline);
    assert_eq!(sticker(&draft).effects[0].kind, domain::EffectKind::Outline);
    let enter = json!({"refs": ["x1"], "movement": "enter_right"});
    call(&mut draft, "adjust_clips", &enter);
    assert!(matches!(
        sticker(&draft).transform.x,
        domain::Animated::Keyframes(_)
    ));
    assert!(draft.call("arrange", &place("a7")).is_err());
}
