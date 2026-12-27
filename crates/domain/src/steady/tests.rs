use super::*;
use crate::edit::{Edge, EditCommand, Placement, TrimMode, apply};
use crate::history::{History, Revision};
use crate::ids::{AssetId, SequenceId, TrackId};
use crate::pace::{Direction, Pace};
use crate::time::Speed;
use crate::timeline::{AssetCatalog, AssetFacts, Canvas, TrackKind};

const TALL: f32 = 0.5625;

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

#[expect(clippy::cast_precision_loss, reason = "a few hundred frames")]
fn filmed(
    asset: AssetId,
    frames: i64,
    place: impl Fn(f32) -> (f32, f32, f32),
    cut_at: Option<i64>,
) -> CameraPath {
    let seen: Vec<_> = (0..frames)
        .map(|index| {
            let (before, now) = (place(index as f32 - 1.0), place(index as f32));
            let turn = now.2 - before.2;
            let (sin, cos) = turn.sin_cos();
            let moved = CameraMove {
                x: now.0 - (before.0 * cos - before.1 * sin),
                y: now.1 - (before.0 * sin + before.1 * cos),
                turn,
                growth: 0.0,
            };
            SeenFrame {
                at: TimeCode::from_ticks(crate::TICKS_PER_SECOND * index / 30),
                moved: (cut_at != Some(index)).then_some(moved),
            }
        })
        .collect();
    let end = TimeCode::from_ticks(crate::TICKS_PER_SECOND * frames / 30);
    let whole = TimeRange::new(TimeCode::ZERO, end).unwrap();
    CameraPath::new(asset, whole, (1920, 1080), &seen).unwrap()
}

fn shaky(frame: f32) -> (f32, f32, f32) {
    let wave = |period: f32, phase: f32| (frame * std::f32::consts::TAU / period + phase).sin();
    (
        0.008 * wave(7.0, 0.3) + 0.006 * wave(12.0, 1.0),
        0.009 * wave(9.0, 0.0) + 0.004 * wave(4.0, 2.0),
        0.006 * wave(11.0, 0.7),
    )
}

#[expect(clippy::cast_precision_loss, reason = "a few hundred frames")]
fn shown(
    path: &CameraPath,
    steady: Steady,
    place: impl Fn(f32) -> (f32, f32, f32),
) -> Vec<[f32; 2]> {
    (0..path.len())
        .map(|index| {
            let (x, y, _) = place(index as f32);
            let view = smooth::view(path, steady, path.time(index));
            view.shown_at([0.5 + x, 0.5 + y / TALL], TALL)
        })
        .collect()
}

#[expect(clippy::cast_precision_loss, reason = "a few hundred frames")]
fn shake(places: &[[f32; 2]]) -> f32 {
    let jumps = places.windows(3).map(|own| {
        let part = |axis: usize| own[0][axis] - 2.0 * own[1][axis] + own[2][axis];
        part(0).powi(2) + (part(1) * TALL).powi(2)
    });
    (jumps.sum::<f32>() / (places.len() - 2) as f32).sqrt()
}

fn raw(frames: usize, place: impl Fn(f32) -> (f32, f32, f32)) -> Vec<[f32; 2]> {
    #[expect(clippy::cast_precision_loss, reason = "a few hundred frames")]
    let at = |index: usize| place(index as f32);
    (0..frames)
        .map(|index| [0.5 + at(index).0, 0.5 + at(index).1 / TALL])
        .collect()
}

fn steadied(path: &CameraPath, strength: f32) -> Steady {
    let zoom = smooth::zoom_needed(path, path.range(), strength, USUAL);
    Steady { strength, zoom }
}

#[test]
fn a_shaky_camera_becomes_smooth_and_more_strength_smooths_more() {
    let path = filmed(AssetId::generate(), 300, shaky, None);
    let before = shake(&raw(300, shaky));
    let left = |strength| shake(&shown(&path, steadied(&path, strength), shaky));
    let (soft, usual) = (left(0.1), left(0.5));
    assert!(usual < before * 0.05, "{usual} of {before}");
    assert!(soft < before * 0.6 && soft > usual, "{soft} of {before}");
    let zoom = steadied(&path, 0.5).zoom;
    assert!((1.02..1.08).contains(&zoom), "{zoom}");
}

#[test]
fn the_borders_never_show_even_when_the_camera_jumps() {
    let wild = |frame: f32| {
        let (x, y, turn) = shaky(frame);
        let away = if (100.0..130.0).contains(&frame) {
            14.0
        } else {
            1.0
        };
        (x * away, y * away, turn * away)
    };
    let path = filmed(AssetId::generate(), 300, wild, None);
    for steady in [
        steadied(&path, 1.0),
        Steady {
            strength: 1.0,
            zoom: 1.0,
        },
    ] {
        for index in 0..path.len() {
            let view = smooth::view(&path, steady, path.time(index));
            for corner in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
                let from = view.source_of(corner, TALL);
                let is_inside = from.iter().all(|side| (-0.002..=1.002).contains(side));
                assert!(is_inside, "{index} {corner:?} {from:?}");
                let back = view.shown_at(from, TALL);
                assert!((back[0] - corner[0]).abs() + (back[1] - corner[1]).abs() < 1e-4);
            }
        }
    }
    assert!(steadied(&path, 1.0).is_at_the_limit());
}

#[test]
fn an_intended_pan_and_a_still_camera_are_kept() {
    let pan = |frame: f32| (-0.004 * frame, 0.001 * frame, 0.0);
    for place in [pan, |_| (0.0, 0.0, 0.0)] {
        let path = filmed(AssetId::generate(), 300, place, None);
        let steady = steadied(&path, 0.5);
        assert!(steady.zoom < 1.002, "{}", steady.zoom);
        for (now, raw) in shown(&path, steady, place).iter().zip(raw(300, place)) {
            assert!((now[0] - raw[0]).abs() < 0.004 && (now[1] - raw[1]).abs() < 0.004);
        }
    }
}

#[test]
fn a_cut_inside_the_recording_does_not_pull_the_picture() {
    let place = |frame: f32| {
        let (x, y, turn) = shaky(frame);
        (x + if frame < 150.0 { 0.0 } else { 0.4 }, y, turn)
    };
    let path = filmed(AssetId::generate(), 300, place, Some(150));
    let steady = steadied(&path, 0.5);
    assert!(steady.zoom < 1.1, "{}", steady.zoom);
    let places = shown(&path, steady, place);
    let jump = places[150][0] - places[149][0];
    assert!((jump - 0.4 * steady.zoom).abs() < 0.03, "{jump}");
    let away =
        |own: &[[f32; 2]], center: f32| own.iter().all(|place| (place[0] - center).abs() < 0.05);
    assert!(away(&places[..150], 0.5));
}

fn sample(asset: AssetId) -> (Timeline, AssetCatalog, ClipId, TrackId) {
    let (track, clip) = (TrackId::generate(), ClipId::generate());
    let catalog = AssetCatalog::from([(
        asset,
        AssetFacts {
            duration: Some(ms(60_000)),
            has_video: true,
            has_audio: false,
        },
    )]);
    let content = Content::Asset {
        asset_id: asset,
        source_start: ms(2000),
        speed: Speed::NORMAL,
    };
    let commands = [
        EditCommand::AddTrack {
            id: track,
            kind: TrackKind::Video,
            name: "V1".into(),
            index: 0,
        },
        EditCommand::AddClips {
            clips: vec![(track, Clip::new(clip, ms(0), ms(4000), content))],
            placement: Placement::Strict,
        },
    ];
    let empty = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    let timeline = apply(&empty, &commands, &catalog).unwrap();
    (timeline, catalog, clip, track)
}

fn views(timeline: &Timeline, at: TimeCode) -> Option<Steadied> {
    let clip = timeline
        .tracks()
        .iter()
        .find_map(|track| track.clip_at(at))?;
    timeline.steadied(clip, clip.source_at(at - clip.start)?)
}

#[test]
fn the_measured_movement_stays_with_the_picture_through_every_edit() {
    let asset = AssetId::generate();
    let (base, catalog, clip, _) = sample(asset);
    let path = Arc::new(filmed(asset, 300, shaky, None));
    let turn_on = EditCommand::Stabilise {
        clip,
        strength: Some(0.5),
        path: Some(path),
    };
    let mut history = History::new(base.clone(), Revision(0));
    history.apply(&[turn_on], &catalog).unwrap();
    let steady = Timeline::clone(history.timeline());
    let expected = views(&steady, ms(3000)).unwrap();
    let edited = |commands: &[EditCommand]| apply(&steady, commands, &catalog).unwrap();

    let cut = edited(&[EditCommand::Split { clip, at: ms(1000) }]);
    assert_eq!(views(&cut, ms(3000)), Some(expected));
    let trimmed = edited(&[EditCommand::Trim {
        clip,
        edge: Edge::Start,
        delta: ms(500),
        mode: TrimMode::Normal,
    }]);
    assert_eq!(views(&trimmed, ms(3000)), Some(expected));
    let faster = edited(&[EditCommand::SetSpeed {
        clip,
        speed: Speed::new(2, 1).unwrap(),
        ripple: false,
    }]);
    assert_eq!(views(&faster, ms(1500)), Some(expected));
    let turned = edited(&[EditCommand::SetPace {
        clip,
        speed: Speed::NORMAL,
        pace: Pace {
            direction: Direction::Backward,
            ..Pace::default()
        },
        ripple: false,
    }]);
    assert_eq!(views(&turned, ms(1000)), Some(expected));
    let nested = edited(&[EditCommand::Nest {
        clips: vec![clip],
        sequence: SequenceId::generate(),
    }]);
    let inner = nested.opened(nested.sequences()[0].id()).unwrap();
    assert_eq!(views(&inner, ms(3000)), Some(expected));

    let text = serde_json::to_string(&steady).unwrap();
    assert_eq!(serde_json::from_str::<Timeline>(&text).unwrap(), steady);
    assert!(history.undo());
    assert_eq!(**history.timeline(), base);
    assert!(history.redo());
    assert_eq!(**history.timeline(), steady);
}

#[test]
fn a_new_strength_needs_no_new_measure_and_a_longer_clip_does() {
    let asset = AssetId::generate();
    let (base, catalog, clip, _) = sample(asset);
    let stabilise = |strength, path| EditCommand::Stabilise {
        clip,
        strength,
        path,
    };
    let path = Arc::new(filmed(asset, 210, shaky, None));
    let steady = apply(&base, &[stabilise(Some(0.5), Some(path))], &catalog).unwrap();
    let own = |timeline: &Timeline| timeline.clip(clip).unwrap().1.clone();
    assert!(steady.is_camera_known(&own(&steady)));
    let stronger = apply(&steady, &[stabilise(Some(1.0), None)], &catalog).unwrap();
    assert_eq!(stronger.paths, steady.paths);
    assert!(own(&stronger).steady.unwrap().zoom > own(&steady).steady.unwrap().zoom);
    let longer = EditCommand::Trim {
        clip,
        edge: Edge::End,
        delta: ms(2000),
        mode: TrimMode::Normal,
    };
    let longer = apply(&stronger, &[longer], &catalog).unwrap();
    assert!(!longer.is_camera_known(&own(&longer)));
    let last = views(&longer, ms(5900)).unwrap().view;
    assert_eq!(Some(last), views(&longer, ms(5100)).map(|own| own.view));
    let off = apply(&steady, &[stabilise(None, None)], &catalog).unwrap();
    assert!(own(&off).steady.is_none() && off.is_camera_known(&own(&off)));
}

#[test]
fn a_video_that_jumps_days_or_years_in_time_is_refused() {
    let hours = |count: i64| ms(count * 3_600_000);
    let whole = TimeRange::new(TimeCode::ZERO, hours(1)).unwrap();
    let measured = |times: [TimeCode; 2]| {
        let moved = Some(CameraMove::default());
        let seen = times.map(|at| SeenFrame { at, moved });
        CameraPath::new(AssetId::generate(), whole, (1920, 1080), &seen)
    };
    assert!(measured([TimeCode::ZERO, hours(1)]).is_some());
    for wrong in [
        [TimeCode::ZERO, hours(100)],
        [hours(-10_000), hours(1)],
        [hours(100), hours(101)],
    ] {
        assert!(measured(wrong).is_none(), "{wrong:?}");
    }
}

#[test]
fn a_changed_project_file_cannot_bring_a_wrong_movement() {
    let path = filmed(AssetId::generate(), 4, shaky, None);
    let good = serde_json::to_value(&path).unwrap();
    assert_eq!(
        serde_json::from_value::<CameraPath>(good.clone()).unwrap(),
        path
    );
    let digits = good["steps"].as_str().unwrap().to_owned();
    for (key, wrong) in [
        ("steps", serde_json::json!("")),
        ("steps", serde_json::json!(digits[1..])),
        ("steps", serde_json::json!(digits.replace('0', "é"))),
        ("steps", serde_json::json!("z".repeat(20))),
        (
            "steps",
            serde_json::json!("0".repeat((MAX_CAMERA_STEPS + 1) * 20)),
        ),
        ("size", serde_json::json!([0, 1080])),
        ("size", serde_json::json!([60_000, 1])),
        ("first", serde_json::json!(-1)),
        ("first", serde_json::json!(i64::MAX)),
    ] {
        let mut changed = good.clone();
        changed[key] = wrong;
        assert!(
            serde_json::from_value::<CameraPath>(changed).is_err(),
            "{key}"
        );
    }
    let mut wild = good;
    wild["steps"] = serde_json::json!("014d7fff7fff7fff7fff".repeat(900));
    let wild = serde_json::from_value::<CameraPath>(wild).unwrap();
    for index in [0, 450, 899] {
        let steady = steadied(&wild, 1.0);
        assert!(steady.is_valid());
        let view = smooth::view(&wild, steady, wild.time(index));
        let place = view.source_of([0.0, 1.0], TALL);
        assert!(place.iter().all(|side| side.is_finite()), "{view:?}");
    }
    for (strength, zoom) in [(0.0, 1.0), (f32::NAN, 1.1), (0.5, 9.0), (2.0, 1.1)] {
        assert!(!Steady { strength, zoom }.is_valid());
    }
}
