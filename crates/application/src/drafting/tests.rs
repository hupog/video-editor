mod options;
mod rhythm;

use super::*;
use domain::{AssetFacts, Canvas, SequenceId, Transcript, TranscriptSegment, TranscriptWord};
use serde_json::json;

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn analysis() -> Analysis {
    let words = (0..60)
        .map(|second| TranscriptWord {
            text: format!("w{second}"),
            range: TimeRange::new(ms(second * 1000), ms(second * 1000 + 900)).unwrap(),
        })
        .collect();
    Analysis {
        transcript: Transcript {
            language: "es".into(),
            segments: vec![TranscriptSegment {
                text: "hola".into(),
                range: TimeRange::new(ms(0), ms(60_000)).unwrap(),
                words,
            }],
        },
        ..Analysis::default()
    }
}

fn base() -> Timeline {
    Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap()
}

fn drafting_on(timeline: &Timeline, asset: AssetId, brief: Option<&Brief>) -> Drafting {
    let facts = AssetFacts {
        duration: Some(ms(60_000)),
        has_video: true,
        has_audio: true,
    };
    let source = Source {
        name: "talk.mp4".into(),
        duration: Some(ms(60_000)),
        has_audio: true,
        analysis: Some(analysis()),
    };
    let catalog = Arc::new(AssetCatalog::from([(asset, facts)]));
    Drafting::new(timeline, None, catalog, vec![(asset, source)], brief).unwrap()
}

fn brief() -> Brief {
    Brief {
        text: "algo".into(),
        duration: TimeRange::new(ms(5000), ms(10_000)).unwrap(),
    }
}

fn add(draft: &mut Drafting, name: &str, from: i64, to: i64) -> String {
    draft
        .call(
            "add_clip",
            &json!({"ref": name, "asset_ref": "a1", "source_in_ms": from,
                "source_out_ms": to}),
        )
        .unwrap()
}

fn order(draft: &Drafting) -> Vec<(i64, i64)> {
    draft
        .timeline
        .track(draft.main)
        .unwrap()
        .clips
        .iter()
        .map(|clip| {
            (
                clip.start.as_millis(),
                clip.source_range().unwrap().start().as_millis(),
            )
        })
        .collect()
}

#[test]
fn clips_are_added_with_linked_sound_and_captions() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 2000, 4000);
    let status = add(&mut draft, "c2", 10_000, 13_000);
    assert_eq!(status, "ok, order: c1 c2, total duration 5.0s");
    assert_eq!(order(&draft), [(0, 2000), (2000, 10_000)]);
    let sound = draft.timeline.track(draft.sound).unwrap();
    assert_eq!(sound.clips.len(), 2);
    let captions = draft.timeline.track(draft.captions).unwrap();
    assert_eq!(captions.end(), ms(5000));
}

#[test]
fn moving_and_trimming_keep_the_main_track_contiguous_and_titles_attached() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 0, 3000);
    add(&mut draft, "c2", 20_000, 24_000);
    draft
        .call("add_title", &json!({"clip_ref": "c2", "text": "Oferta"}))
        .unwrap();
    draft
        .call("move_clip", &json!({"ref": "c2", "before_ref": "c1"}))
        .unwrap();
    assert_eq!(order(&draft), [(0, 20_000), (4000, 0)]);
    draft
        .call(
            "trim_clip",
            &json!({"ref": "c2", "source_in_ms": 21_000, "source_out_ms": 23_000}),
        )
        .unwrap();
    assert_eq!(order(&draft), [(0, 21_000), (2000, 0)]);
    let titles = &draft.timeline.track(draft.titles).unwrap().clips;
    assert_eq!(titles.len(), 1);
    assert_eq!((titles[0].start, titles[0].end()), (ms(0), ms(2000)));
}

#[test]
fn a_failed_call_leaves_the_draft_as_it_was() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 0, 3000);
    let before = (draft.timeline.clone(), draft.commands.len());
    for (tool, input) in [
        (
            "trim_clip",
            json!({"ref": "c1", "source_in_ms": 50_000, "source_out_ms": 90_000}),
        ),
        ("move_clip", json!({"ref": "c1", "before_ref": "c9"})),
        ("remove_clip", json!({"ref": "c9"})),
        ("remove_clip", json!({"ref": "c1", "extra": 1})),
        ("unknown", json!({})),
    ] {
        assert!(draft.call(tool, &input).is_err(), "{tool} must fail");
    }
    assert_eq!((draft.timeline.clone(), draft.commands.len()), before);
    assert!(draft.find("c1").is_ok());
}

#[test]
fn finishing_requires_the_requested_duration() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    let finish = json!({"summary": "Listo"});
    assert!(draft.call("finish_draft", &finish).is_err());
    add(&mut draft, "c1", 0, 3000);
    let error = draft.call("finish_draft", &finish).unwrap_err();
    assert!(error.contains("3.0s"), "{error}");
    add(&mut draft, "c2", 5000, 8000);
    draft.call("finish_draft", &finish).unwrap();
    draft.call("finish_draft", &finish).unwrap();
    assert_eq!(draft.summary(), Some("Listo"));
}

#[test]
fn a_new_draft_is_read_back_once_before_it_closes() {
    let asset = AssetId::generate();
    let mut draft = drafting_on(&base(), asset, Some(&brief()));
    let finish = json!({"summary": "Listo"});
    add(&mut draft, "c1", 20_000, 23_000);
    add(&mut draft, "c2", 5000, 8000);
    let script = draft.call("finish_draft", &finish).unwrap();
    assert!(
        script.contains("c1: w20 w21 w22\nc2: w5 w6 w7\n"),
        "{script}"
    );
    assert_eq!(draft.summary(), None);
    draft.call("finish_draft", &finish).unwrap();
    assert_eq!(draft.summary(), Some("Listo"));

    let mut refined = drafting_on(&draft.timeline, asset, None);
    let edit = refined.call("finish_draft", &finish).unwrap();
    assert!(edit.contains("c1: asset a1"), "{edit}");
    refined.call("finish_draft", &finish).unwrap();
    assert_eq!(refined.summary(), Some("Listo"));
    let same = json!({"ref": "c2", "before_ref": ""});
    let error = refined.call("move_clip", &same).unwrap_err();
    assert!(error.contains("before_ref c1"), "{error}");
}

#[test]
fn refining_sees_existing_clips_and_a_new_draft_replaces_them() {
    let asset = AssetId::generate();
    let mut first = drafting_on(&base(), asset, Some(&brief()));
    add(&mut first, "c1", 0, 6000);
    let edited = first.timeline.clone();

    let refined = drafting_on(&edited, asset, None);
    assert!(refined.describe_timeline().contains("source 0-6000 ms"));
    assert_eq!(refined.commands, []);

    let restarted = drafting_on(&edited, asset, Some(&brief()));
    assert_eq!(restarted.main_end(), TimeCode::ZERO);
    assert_eq!(restarted.timeline.tracks().len(), 4);
}

#[test]
fn replaying_the_commands_gives_the_same_timeline() {
    let start = base();
    let mut draft = drafting_on(&start, AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 1000, 4000);
    add(&mut draft, "c2", 7000, 9000);
    draft
        .call("set_caption_style", &json!({"style": "karaoke"}))
        .unwrap();
    draft.call("remove_clip", &json!({"ref": "c1"})).unwrap();
    let catalog = Arc::clone(&draft.catalog);
    let expected = draft.timeline.clone();
    let commands = draft.into_commands(Vec::new(), Arc::clone(&catalog));
    assert_eq!(
        apply(&start, &commands.unwrap(), &catalog).unwrap(),
        expected
    );
}

#[test]
fn the_brand_is_used_by_name() {
    let draft = drafting_on(&base(), AssetId::generate(), None);
    let mut draft = draft.with_brand(kit()).unwrap();
    draft
        .call("set_text_design", &json!({"text_color": "ROJO vivo"}))
        .unwrap();
    assert_eq!(draft.timeline.text_style().fill, [200, 10, 10]);
    let wrong = draft.call("use_brand_template", &json!({"name": "Otra"}));
    assert!(wrong.unwrap_err().contains("\"Titular\""));
    draft
        .call("use_brand_template", &json!({"name": "titular"}))
        .unwrap();
    assert_eq!(draft.timeline.text_style().fill, [255; 3]);
    draft.call("set_brand", &json!({"shown": false})).unwrap();
    assert_eq!(draft.brand_choice(), Some(false));
    let plain = drafting_on(&base(), AssetId::generate(), None);
    assert_eq!(plain.describe_brand(), "");
    assert_eq!(plain.tools().len() + 2, draft.tools().len());
}

fn kit() -> BrandKit {
    BrandKit {
        colors: vec![domain::BrandColor {
            name: "Rojo vivo".into(),
            value: [200, 10, 10],
        }],
        logos: vec![domain::BrandFile {
            name: "Logo".into(),
            file: "logo.png".into(),
        }],
        templates: vec![domain::BrandTemplate {
            name: "Titular".into(),
            style: domain::TextStyle::default(),
            captions: StyleId::new("word"),
        }],
        ..BrandKit::default()
    }
}

#[test]
fn tool_schemas_are_closed_objects() {
    let complete = drafting_on(&base(), AssetId::generate(), None);
    let complete = complete.with_brand(kit()).unwrap();
    for tool in complete.tools() {
        assert_eq!(tool.input_schema["additionalProperties"], json!(false));
        assert_eq!(tool.input_schema["type"], json!("object"));
    }
}

#[test]
fn the_same_words_are_not_used_twice() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 0, 6000);
    let again = json!({"ref": "c2", "asset_ref": "a1", "source_in_ms": 500, "source_out_ms": 5500});
    let error = draft.call("add_clip", &again).unwrap_err();
    assert!(error.contains("c1"), "{error}");
}

#[test]
fn refining_keeps_the_manual_work_on_the_clips_it_changes() {
    let asset = AssetId::generate();
    let mut first = drafting_on(&base(), asset, Some(&brief()));
    add(&mut first, "c1", 0, 4000);
    add(&mut first, "c2", 10_000, 14_000);
    let chosen = first.find("c2").unwrap().id;
    let music = Clip::new(
        ClipId::generate(),
        ms(0),
        ms(20_000),
        Content::Asset {
            asset_id: asset,
            source_start: ms(30_000),
            speed: Speed::NORMAL,
        },
    );
    let bed = TrackId::generate();
    let look = domain::Transform {
        scale: domain::Animated::Fixed(1.5),
        ..domain::Transform::default()
    };
    let manual = [
        EditCommand::SetTransform {
            clip: chosen,
            transform: look.clone(),
        },
        EditCommand::AddTrack {
            id: bed,
            kind: TrackKind::Audio,
            name: "A2".into(),
            index: usize::MAX,
        },
        EditCommand::AddClips {
            clips: vec![(bed, music)],
            placement: Placement::Strict,
        },
    ];
    let edited = apply(&first.timeline, &manual, &first.catalog).unwrap();
    let mut refined = drafting_on(&edited, asset, None);
    refined
        .call("move_clip", &json!({"ref": "c2", "before_ref": "c1"}))
        .unwrap();
    refined
        .call(
            "trim_clip",
            &json!({"ref": "c2", "source_in_ms": 9000, "source_out_ms": 13_000}),
        )
        .unwrap();
    assert_eq!(order(&refined), [(0, 9000), (4000, 0)]);
    let clip = refined.find("c2").unwrap();
    assert_eq!((clip.id, &clip.transform), (chosen, &look));
    let music = &refined.timeline.track(bed).unwrap().clips;
    assert_eq!(music.len(), 1);
    assert_eq!((music[0].start, music[0].duration), (ms(0), ms(20_000)));
    let spoken: Vec<_> = refined
        .timeline
        .track(refined.captions)
        .unwrap()
        .clips
        .iter()
        .filter_map(|clip| match &clip.content {
            Content::Caption { words, .. } => Some(words),
            _ => None,
        })
        .flatten()
        .map(|word| word.text.as_str())
        .collect();
    assert_eq!(spoken, ["w9", "w10", "w11", "w12", "w0", "w1", "w2", "w3"]);
}

#[test]
fn a_clip_can_be_replaced_by_a_completely_different_part() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 20_000, 23_000);
    add(&mut draft, "c2", 5000, 8000);
    for (from, to) in [(40_000, 44_000), (1000, 3000)] {
        draft
            .call(
                "trim_clip",
                &json!({"ref": "c1", "source_in_ms": from, "source_out_ms": to}),
            )
            .unwrap();
        assert_eq!(order(&draft), [(0, from), (to - from, 5000)]);
    }
    assert!(draft.script().starts_with("c1: w1 w2\n"));
    let captions = &draft.timeline.track(draft.captions).unwrap().clips;
    assert_eq!(captions.last().unwrap().end(), ms(5000));
}

#[test]
fn the_file_name_works_as_a_reference() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    let input =
        json!({"ref": "c1", "asset_ref": "talk.mp4", "source_in_ms": 0, "source_out_ms": 3000});
    draft.call("add_clip", &input).unwrap();
}

#[test]
fn a_change_can_see_and_remove_a_title() {
    let asset = AssetId::generate();
    let mut first = drafting_on(&base(), asset, Some(&brief()));
    add(&mut first, "c1", 0, 6000);
    let title = json!({"clip_ref": "c1", "text": "Oferta"});
    first.call("add_title", &title).unwrap();
    let mut refined = drafting_on(&first.timeline, asset, None);
    let shown = refined.describe_timeline();
    assert!(shown.contains("says: w0 w1"), "{shown}");
    assert!(shown.contains("title over c1: Oferta"), "{shown}");
    let clip = json!({"clip_ref": "c1"});
    refined.call("remove_title", &clip).unwrap();
    assert!(!refined.describe_timeline().contains("Oferta"));
    assert!(refined.call("remove_title", &clip).is_err());
}

#[test]
fn captions_can_be_translated_and_hidden_without_losing_their_time() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 2000, 12_000);
    let times = |draft: &Drafting| -> Vec<_> {
        let captions = draft.captions_in_order();
        captions
            .iter()
            .map(|clip| (clip.id, clip.start, clip.duration))
            .collect()
    };
    let before = times(&draft);
    let listed = draft.call("read_captions", &json!({})).unwrap();
    assert!(listed.starts_with("s1: w2 w3"), "{listed}");
    assert!(before.len() >= 2);
    let changed = json!({"captions": [
        {"ref": "s1", "text": "one two three four five six seven"},
    ]});
    draft.call("set_captions", &changed).unwrap();
    assert_eq!(times(&draft), before);
    assert!(
        draft
            .describe_timeline()
            .contains("s1: one two three four five six seven\ns2: w")
    );

    let hide = json!({"captions": [{"ref": "s1", "text": ""}]});
    draft.call("set_captions", &hide).unwrap();
    assert_eq!(times(&draft), before[1..]);
    assert!(draft.describe_timeline().contains("s2: w"));
    assert!(draft.call("set_captions", &hide).is_err());
}

#[test]
fn texts_transitions_zoom_and_sound_follow_the_request() {
    let mut draft = drafting_on(&base(), AssetId::generate(), None);
    add(&mut draft, "c1", 0, 3000);
    add(&mut draft, "c2", 4000, 6000);
    draft
        .call(
            "set_text_design",
            &json!({"text_color": "#102030", "size_percent": 130}),
        )
        .unwrap();
    draft
        .call("set_transition", &json!({"ref": "c2", "style": "dissolve"}))
        .unwrap();
    draft
        .call(
            "set_zoom",
            &json!({"ref": "c1", "start_percent": 100, "end_percent": 120}),
        )
        .unwrap();
    draft
        .call(
            "set_sound",
            &json!({"ref": "c1", "volume_db": -6, "clean_voice": true}),
        )
        .unwrap();
    let timeline = draft.timeline();
    assert_eq!(timeline.text_style().fill, [16, 32, 48]);
    let main: Vec<_> = timeline
        .tracks()
        .iter()
        .find(|track| track.kind == TrackKind::Video)
        .unwrap()
        .clips
        .iter()
        .collect();
    assert!(main[1].transition_in.is_some());
    let middle = main[0].transform.scale.sample(ms(1500));
    assert!((middle - 1.1).abs() < 1e-3);
    let sound = timeline
        .clips()
        .find(|(track, _)| track.kind == TrackKind::Audio)
        .unwrap()
        .1;
    assert!(
        sound.sound.clean_voice && (sound.sound.gain_db.sample(TimeCode::ZERO) + 6.0).abs() < 1e-3
    );
    for (name, input) in [
        ("set_text_design", json!({"text_color": "red"})),
        ("set_text_design", json!({"size_percent": 900})),
        (
            "set_zoom",
            json!({"ref": "c1", "start_percent": 20, "end_percent": 120}),
        ),
        ("set_sound", json!({"ref": "c9", "volume_db": 1})),
    ] {
        assert!(draft.call(name, &input).is_err(), "{name} {input}");
    }
}

#[test]
fn clips_are_nested_opened_and_put_back_by_the_assistant() {
    let asset = AssetId::generate();
    let mut draft = drafting_on(&base(), asset, Some(&brief()));
    add(&mut draft, "c1", 0, 2000);
    add(&mut draft, "c2", 10_000, 12_000);
    add(&mut draft, "c3", 20_000, 22_000);
    let before = draft.timeline.clone();
    let apart = json!({"refs": ["c1", "c3"], "ref": "n1"});
    assert!(draft.call("nest_clips", &apart).is_err());
    assert_eq!(draft.timeline, before);
    let together = json!({"refs": ["c2", "c3"], "ref": "n1"});
    let status = draft.call("nest_clips", &together).unwrap();
    assert_eq!(status, "ok, order: c1 n1, total duration 6.0s");
    let shown = draft.describe_timeline();
    assert!(shown.contains("n1: nested clip with 2 clips"), "{shown}");
    assert!(shown.contains("says: w10 w11 w20 w21"), "{shown}");

    let inside = draft.call("open_nested", &json!({"ref": "n1"})).unwrap();
    assert!(
        inside.contains("c1: asset a1 source 10000-12000"),
        "{inside}"
    );
    draft.call("remove_clip", &json!({"ref": "c2"})).unwrap();
    let outside = draft.call("close_nested", &json!({})).unwrap();
    assert!(
        outside.contains("c2: nested clip with 1 clips"),
        "{outside}"
    );
    assert!(draft.call("close_nested", &json!({})).is_err());

    draft.call("unnest_clip", &json!({"ref": "c2"})).unwrap();
    assert_eq!(order(&draft), [(0, 0), (2000, 10_000)]);
    let replayed = apply(&base(), &draft.commands, &draft.catalog).unwrap();
    assert_eq!(replayed.tracks(), draft.timeline.tracks());
}

#[test]
fn the_assistant_is_told_what_unnesting_drops() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 0, 3000);
    let nest = json!({"refs": ["c1"], "ref": "n1"});
    draft.call("nest_clips", &nest).unwrap();
    let faster = json!({"refs": ["n1"], "changes": [{"property": "speed", "value": [200]}]});
    draft.call("adjust_clips", &faster).unwrap();
    let told = draft.call("unnest_clip", &json!({"ref": "n1"})).unwrap();
    assert!(told.contains("n1 had its own speed, now lost"), "{told}");
    let nest = json!({"refs": ["c1"], "ref": "n2"});
    draft.call("nest_clips", &nest).unwrap();
    let told = draft.call("unnest_clip", &json!({"ref": "n2"})).unwrap();
    assert!(!told.contains("lost"), "{told}");
}

#[test]
fn finishing_inside_a_nested_clip_checks_the_whole_edit() {
    let mut draft = drafting_on(&base(), AssetId::generate(), Some(&brief()));
    add(&mut draft, "c1", 0, 3000);
    add(&mut draft, "c2", 10_000, 13_000);
    draft
        .call("nest_clips", &json!({"refs": ["c2"], "ref": "n1"}))
        .unwrap();
    draft.call("open_nested", &json!({"ref": "n1"})).unwrap();
    let done = json!({"summary": "Listo"});
    let read = draft.call("finish_draft", &done).unwrap();
    assert!(
        read.contains("c1: w0 w1 w2") && read.contains("c2: w10"),
        "{read}"
    );
    assert_eq!(draft.scope(), None);
}

#[test]
fn every_tool_says_its_properties_even_without_any() {
    for tool in tools(&kit()) {
        assert!(tool.input_schema["properties"].is_object(), "{}", tool.name);
    }
}

#[test]
fn the_assistant_uses_every_effect_and_can_change_animate_and_remove_it() {
    let mut draft = drafting_on(&base(), AssetId::generate(), None);
    add(&mut draft, "c1", 0, 4000);
    let kinds = serde_json::to_value(schema_for!(domain::EffectKind)).unwrap();
    let guide = super::effects::tool().description;
    for kind in kinds["enum"].as_array().unwrap() {
        let name = kind.as_str().unwrap();
        assert!(
            guide.contains(&format!(" {name}:")),
            "{name} is not explained"
        );
        for remove in [false, true] {
            let input = json!({"ref": "c1", "effect": name, "remove": remove});
            draft.call("set_effect", &input).unwrap();
        }
    }
    let glow = |values| json!({"ref": "c1", "effect": "glow", "values": values});
    let border = json!({"ref": "c1", "effect": "border", "colors": ["#FF0000"], "position": 0});
    draft.call("set_effect", &glow(json!([]))).unwrap();
    draft.call("set_effect", &border).unwrap();
    let size = json!([{"name": "size", "value": 90}]);
    draft.call("set_effect", &glow(size)).unwrap();
    let points = json!({"ref": "c1", "effect": "glow", "curve": "ease_in", "values": [
        {"name": "amount", "at_ms": 0, "value": 0},
        {"name": "amount", "at_ms": 1000, "value": 100}]});
    draft.call("set_effect", &points).unwrap();
    let clip = draft.find("c1").unwrap();
    assert_eq!(clip.effects.len(), 2);
    assert_eq!(clip.effects[0].colors, [[255, 0, 0]]);
    let shown = |parameter, at| clip.effects[1].sample(parameter, ms(at));
    assert!((shown(domain::EffectParameter::Size, 0) - 90.0).abs() < 1e-4);
    assert!(shown(domain::EffectParameter::Amount, 500) < 40.0);
    assert!(draft.describe_timeline().contains("effect: glow"));
    let wrong = glow(json!([{"name": "size", "value": 500}]));
    assert!(draft.call("set_effect", &wrong).is_err());
}

#[test]
fn the_assistant_reaches_every_transition_blend_mode_and_movement() {
    let mut draft = drafting_on(&base(), AssetId::generate(), None);
    add(&mut draft, "c1", 0, 4000);
    let schemas = [
        ("set_transition", "style"),
        ("adjust_clips", "blend"),
        ("adjust_clips", "movement"),
    ];
    for (tool, field) in schemas {
        let spec = tools(&kit())
            .into_iter()
            .find(|spec| spec.name == tool)
            .unwrap();
        let written = spec.input_schema["properties"][field].clone();
        let names = written["enum"].as_array().unwrap_or_else(|| {
            panic!("{tool} has no plain list of names: {written}");
        });
        assert!(names.len() >= 9);
        for name in names {
            let mut input = if tool == "adjust_clips" {
                json!({"refs": ["c1"]})
            } else {
                json!({"ref": "c1"})
            };
            input[field] = name.clone();
            draft.call(tool, &input).unwrap();
        }
    }
    let slow = json!({"ref": "c1", "style": "iris", "duration_ms": 1500, "curve": "smooth"});
    draft.call("set_transition", &slow).unwrap();
    let transition = draft.find("c1").unwrap().transition_in.unwrap();
    assert_eq!(transition.duration, ms(1500));
    assert_eq!(transition.easing, Easing::Smooth);
}
