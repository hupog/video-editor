use super::*;
use crate::edit::{EditCommand, EditError, Placement, apply};
use crate::ids::{ClipId, SequenceId, StyleId, TrackId};
use crate::timeline::{AssetCatalog, Canvas, Clip, Content, Timeline, Title, TrackKind};

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn motion(kind: MotionKind, millis: i64) -> Motion {
    Motion {
        kind,
        duration: ms(millis),
    }
}

fn placed(content: Content, graphic: Graphic) -> (Timeline, ClipId) {
    let mut clip = Clip::new(ClipId::generate(), TimeCode::ZERO, ms(4000), content);
    clip.graphic = graphic;
    let (id, track) = (clip.id, TrackId::generate());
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
    let timeline = apply(&empty, &commands, &AssetCatalog::new()).unwrap();
    (timeline, id)
}

fn title() -> Content {
    Content::Title {
        title: Title {
            text: "Hola".into(),
            style: StyleId::new("title"),
        },
    }
}

fn bar() -> Shape {
    Shape {
        kind: ShapeKind::Rectangle,
        width: 1.0,
        height: 0.02,
        roundness: 0.0,
        fill: Some([255; 3]),
        outline: None,
        fills_up: true,
    }
}

#[test]
fn a_text_enters_stays_and_leaves() {
    let graphic = Graphic {
        entrance: Some(motion(MotionKind::SlideLeft, 500)),
        exit: Some(motion(MotionKind::Fade, 1000)),
        ..Graphic::default()
    };
    let at = |millis| graphic.pose(ms(millis), ms(4000));
    assert!((at(0).x - 1.0).abs() < 1e-3 && at(250).x > 0.4 && at(250).x < 0.6);
    assert_eq!(at(500), Pose::STILL);
    assert_eq!(at(3000), Pose::STILL);
    assert!((at(3500).opacity - 0.5).abs() < 1e-3);
    assert!(at(3999).opacity < 0.01);
}

#[test]
fn a_short_clip_still_shows_the_whole_entrance_and_exit() {
    let graphic = Graphic {
        entrance: Some(motion(MotionKind::Typewriter, 5000)),
        exit: Some(motion(MotionKind::SlideDown, 5000)),
        ..Graphic::default()
    };
    let at = |millis| graphic.pose(ms(millis), ms(1000));
    assert_eq!(at(250).reveal, Reveal::Letters(0.5));
    assert_eq!(at(500), Pose::STILL);
    assert!(at(990).y > 0.95);
}

#[test]
fn a_pop_goes_past_its_size_and_comes_back() {
    let graphic = Graphic {
        entrance: Some(motion(MotionKind::Pop, 1000)),
        ..Graphic::default()
    };
    let scale = |millis| graphic.pose(ms(millis), ms(4000)).scale;
    assert!(scale(0) < 0.01 && scale(700) > 1.1 && (scale(1000) - 1.0).abs() < 1e-3);
}

#[test]
fn a_count_shows_every_number_the_same_time() {
    let count = |from, to| Count {
        from,
        to,
        clock: false,
    };
    let shown: Vec<_> = [0.0, 0.19, 0.2, 0.5, 0.99, 1.0]
        .map(|progress| count(5, 1).written("", progress))
        .into();
    assert_eq!(shown, ["5", "5", "4", "3", "1", "1"]);
    assert_eq!(count(0, 100).written("{} €", 1.0), "100 €");
    let clock = Count {
        clock: true,
        ..count(75, 0)
    };
    assert_eq!(clock.written("Quedan {}", 0.0), "Quedan 1:15");
}

#[test]
fn a_split_continues_the_run_and_keeps_one_entrance_and_one_exit() {
    let graphic = Graphic {
        entrance: Some(motion(MotionKind::Pop, 300)),
        exit: Some(motion(MotionKind::Fade, 300)),
        ..Graphic::default()
    };
    let (timeline, clip) = placed(Content::Shape { shape: bar() }, graphic);
    let split = EditCommand::Split { clip, at: ms(1000) };
    let timeline = apply(&timeline, &[split], &AssetCatalog::new()).unwrap();
    let clips = &timeline.tracks()[0].clips;
    let (left, right) = (&clips[0], &clips[1]);
    assert!(left.graphic.entrance.is_some() && left.graphic.exit.is_none());
    assert!(right.graphic.entrance.is_none() && right.graphic.exit.is_some());
    let end = left.graphic.progress(left.duration, left.duration);
    let start = right.graphic.progress(TimeCode::ZERO, right.duration);
    assert!((end - 0.25).abs() < 1e-3 && (start - end).abs() < 1e-6);
}

#[test]
fn covering_the_end_of_a_progress_bar_does_not_make_it_faster() {
    let (timeline, _) = placed(Content::Shape { shape: bar() }, Graphic::default());
    let track = timeline.tracks()[0].id;
    let over = Clip::new(ClipId::generate(), ms(2000), ms(2000), title());
    let add = EditCommand::AddClips {
        clips: vec![(track, over)],
        placement: Placement::Overwrite,
    };
    let timeline = apply(&timeline, &[add], &AssetCatalog::new()).unwrap();
    let left = &timeline.tracks()[0].clips[0];
    assert!((left.graphic.run.to - 0.5).abs() < 1e-3);
}

#[test]
fn wrong_values_and_wrong_clips_are_refused() {
    let (timeline, clip) = placed(title(), Graphic::default());
    let change = |command| apply(&timeline, &[command], &AssetCatalog::new());
    let graphic = Graphic {
        entrance: Some(motion(MotionKind::Fade, 0)),
        ..Graphic::default()
    };
    assert!(change(EditCommand::SetGraphic { clip, graphic }).is_err());
    let design = TextStyle {
        letter_spacing: f32::NAN,
        ..TextStyle::default()
    };
    let graphic = Graphic {
        design: Some(Box::new(design)),
        ..Graphic::default()
    };
    assert!(change(EditCommand::SetGraphic { clip, graphic }).is_err());
    let shape = bar();
    let wrong = change(EditCommand::SetShape { clip, shape });
    assert_eq!(wrong.unwrap_err(), EditError::NotApplicable);
}

#[test]
fn an_old_clip_loads_and_a_plain_one_is_saved_as_before() {
    let (timeline, clip) = placed(title(), Graphic::default());
    let (_, clip) = timeline.clip(clip).unwrap();
    let saved = serde_json::to_value(clip).unwrap();
    assert!(saved.get("graphic").is_none());
    assert_eq!(&serde_json::from_value::<Clip>(saved).unwrap(), clip);
    let old = r#"{"fill":[1,2,3],"accent":[4,5,6],"size":1.0,"caption_height":0.7}"#;
    let old: TextStyle = serde_json::from_str(old).unwrap();
    let same = TextStyle {
        fill: [1, 2, 3],
        accent: [4, 5, 6],
        caption_height: 0.7,
        ..TextStyle::default()
    };
    assert_eq!(old, same);
}
