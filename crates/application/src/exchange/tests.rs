use super::montage::{Cut, Medium, Montage, Shown};
use super::*;
use domain::{
    Asset, AssetCatalog, AssetId, Canvas, Clip, ClipId, Content, EditCommand, LinkId, MediaInfo,
    MediaKind, Placement, SequenceId, Speed, StyleId, Timeline, Title, TrackId, TrackKind,
    Transition, TransitionKind,
};
use std::path::PathBuf;

const DRIVE: &str = "C:";
const PAL: Canvas = Canvas {
    width: 1920,
    height: 804,
    frame_rate: FrameRate::FPS_30,
};

fn canvas(num: u32, den: u32) -> Canvas {
    Canvas {
        frame_rate: FrameRate::new(num, den).unwrap(),
        ..PAL
    }
}

fn asset(name: &str, seconds: i64, kind: MediaKind) -> Asset {
    Asset {
        id: AssetId::generate(),
        path: PathBuf::from(format!("{DRIVE}\\Vídeos de Ana\\{name}")),
        content_hash: name.into(),
        info: MediaInfo {
            kind,
            duration: Some(TimeCode::from_millis(seconds * 1000)),
            width: 1920,
            height: 1080,
            rotation_degrees: 0,
            frame_rate: Some(FrameRate::new(25, 1).unwrap()),
            has_audio: true,
            is_hdr: false,
        },
    }
}

fn edited(timeline: &Timeline, commands: &[EditCommand], assets: &[Asset]) -> Timeline {
    let known: AssetCatalog = assets
        .iter()
        .map(|asset| (asset.id, asset.facts()))
        .collect();
    domain::apply(timeline, commands, &known).unwrap()
}

struct Sample {
    timeline: Timeline,
    assets: Vec<Asset>,
}

fn sample(canvas: Canvas) -> Sample {
    let rate = canvas.frame_rate;
    let at = |frame| rate.time_of_frame(frame);
    let assets = vec![
        asset("toma & \"uno\".mov", 60, MediaKind::Video),
        asset("dos.mp4", 40, MediaKind::Video),
        asset("música.wav", 90, MediaKind::Audio),
    ];
    let tracks = [
        TrackKind::Video,
        TrackKind::Video,
        TrackKind::Audio,
        TrackKind::Audio,
    ]
    .map(|kind| (TrackId::generate(), kind));
    let mut commands: Vec<_> = tracks
        .iter()
        .map(|(id, kind)| crate::manual::add_track(*id, *kind, "pista"))
        .collect();
    let part = |asset: usize, (start, length): (i64, i64), from: i64, speed: Speed| {
        let content = Content::Asset {
            asset_id: assets[asset].id,
            source_start: at(from),
            speed,
        };
        Clip::new(ClipId::generate(), at(start), at(length), content)
    };
    let double = Speed::new(2, 1).unwrap();
    let mut clips = Vec::new();
    for (asset, place, from, speed) in [
        (0, (0, 48), 24, Speed::NORMAL),
        (1, (48, 24), 0, double),
        (0, (96, 24), 240, Speed::NORMAL),
    ] {
        let link = LinkId::generate();
        for track in [tracks[0].0, tracks[2].0] {
            let mut clip = part(asset, place, from, speed);
            clip.link = Some(link);
            clips.push((track, clip));
        }
    }
    let mut silent = part(1, (60, 50), 100, Speed::NORMAL);
    silent.transition_in = Some(Transition::new(TransitionKind::Dissolve, at(6)));
    clips.push((tracks[1].0, silent));
    let mut music = part(2, (0, 120), 12, Speed::NORMAL);
    music.sound.gain_db = domain::Animated::Fixed(-12.0);
    clips.push((tracks[3].0, music));
    let title = Title {
        text: "Hola <mundo>".into(),
        style: StyleId::new("title"),
    };
    let title = Clip::new(ClipId::generate(), at(0), at(36), Content::Title { title });
    clips.push((tracks[1].0, title));
    commands.push(EditCommand::AddClips {
        clips,
        placement: Placement::Strict,
    });
    let empty = Timeline::new(SequenceId::generate(), canvas).unwrap();
    Sample {
        timeline: edited(&empty, &commands, &assets),
        assets,
    }
}

type Place = (TrackKind, usize, Option<AssetId>, [i64; 4], (u32, u32), f32);

fn places(timeline: &Timeline) -> Vec<Place> {
    let mut found = Vec::new();
    for kind in [TrackKind::Video, TrackKind::Audio] {
        let tracks = timeline.tracks().iter().filter(|track| track.kind == kind);
        for (track, number) in tracks.zip(0..) {
            for clip in &track.clips {
                let (asset, source, speed) = match &clip.content {
                    Content::Asset {
                        asset_id,
                        source_start,
                        speed,
                    } => (Some(*asset_id), *source_start, *speed),
                    _ => (None, TimeCode::ZERO, Speed::NORMAL),
                };
                let gain = clip.sound.gain_db.sample(TimeCode::ZERO);
                found.push((
                    kind,
                    number,
                    asset,
                    [
                        clip.start.as_millis(),
                        clip.duration.as_millis(),
                        source.as_millis(),
                        i64::from(clip.link.is_some()),
                    ],
                    (speed.num() / speed.den(), 1),
                    gain,
                ));
            }
        }
    }
    found
}

fn imported(montage: &Montage, assets: &[Asset]) -> (Timeline, Vec<LossDto>) {
    let found: Vec<_> = montage
        .media
        .iter()
        .map(|medium| Found {
            asset: assets
                .iter()
                .find(|asset| file_name(&asset.path.to_string_lossy()) == medium.name)
                .unwrap()
                .clone(),
            is_missing: false,
        })
        .collect();
    let empty = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    let placed = placed(montage, &empty, &found);
    (
        edited(&empty, &placed.commands, assets),
        placed.losses.listed(),
    )
}

#[test]
fn an_edit_written_as_fcpxml_comes_back_with_the_same_cuts() {
    for (num, den) in [(24_000, 1001), (24, 1), (25, 1), (60_000, 1001), (60, 1)] {
        let Sample { timeline, assets } = sample(canvas(num, den));
        let mut montage = taken("Escena", &timeline, &assets);
        let text = written(ExchangeKindDto::Fcpxml, &mut montage).unwrap();
        let back = read(ExchangeKindDto::Fcpxml, &text, FrameRate::FPS_30).unwrap();
        assert_eq!((back.name.as_str(), back.media.len()), ("Escena", 3));
        let (again, losses) = imported(&back, &assets);
        assert_eq!(again.canvas(), timeline.canvas());
        assert_eq!(places(&again), places(&timeline), "{num}/{den}\n{text}");
        assert_eq!(losses, []);
        let transitions = LossDto {
            kind: LossKindDto::Transitions,
            count: 1,
        };
        assert_eq!(montage.losses.listed(), [transitions]);
    }
}

#[test]
fn an_effect_and_a_blend_that_stay_behind_are_reported() {
    let Sample { timeline, assets } = sample(canvas(24, 1));
    let looks = |timeline: &Timeline| {
        let losses = taken("Escena", timeline, &assets).losses.listed();
        losses.iter().any(|loss| loss.kind == LossKindDto::Looks)
    };
    assert!(!looks(&timeline));
    let clip = timeline.tracks()[0].clips[0].id;
    for change in [
        EditCommand::SetEffects {
            clip,
            effects: vec![domain::Effect::new(domain::EffectKind::Glow)],
        },
        EditCommand::SetBlend {
            clip,
            blend: domain::BlendMode::Screen,
        },
        EditCommand::Stabilise {
            clip,
            strength: Some(0.5),
            path: None,
        },
    ] {
        assert!(looks(&edited(&timeline, &[change], &assets)));
    }
}

#[test]
fn a_shape_stays_behind_and_is_reported() {
    let Sample { timeline, assets } = sample(canvas(24, 1));
    let shape = domain::Shape {
        kind: domain::ShapeKind::Rectangle,
        width: 0.5,
        height: 0.5,
        roundness: 0.0,
        fill: Some([255; 3]),
        outline: None,
        fills_up: false,
    };
    let track = TrackId::generate();
    let second = TimeCode::from_millis(1000);
    let content = Content::Shape { shape };
    let clip = Clip::new(ClipId::generate(), TimeCode::ZERO, second, content);
    let commands = [
        crate::manual::add_track(track, TrackKind::Video, "formas"),
        EditCommand::AddClips {
            clips: vec![(track, clip)],
            placement: Placement::Strict,
        },
    ];
    let montage = taken("Escena", &edited(&timeline, &commands, &assets), &assets);
    let losses = montage.losses.listed();
    assert!(losses.iter().any(|loss| loss.kind == LossKindDto::Shapes));
}

#[test]
fn every_time_of_the_fcpxml_is_a_whole_frame_and_every_reference_exists() {
    let Sample { timeline, assets } = sample(canvas(24_000, 1001));
    let mut montage = taken("Escena", &timeline, &assets);
    let text = written(ExchangeKindDto::Fcpxml, &mut montage).unwrap();
    if let Ok(path) = std::env::var("VIDEO_EDITOR_FCPXML") {
        std::fs::write(path, &text).unwrap();
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(&text, options).unwrap();
    let ids: Vec<_> = document
        .descendants()
        .filter_map(|node| node.attribute("id"))
        .collect();
    for node in document.descendants() {
        for name in ["ref", "format"] {
            assert!(node.attribute(name).is_none_or(|id| ids.contains(&id)));
        }
        if matches!(node.tag_name().name(), "asset-clip" | "gap" | "title") {
            for name in ["offset", "start", "duration"] {
                let time = node.attribute(name).unwrap().trim_end_matches('s');
                let (top, bottom) = time.split_once('/').unwrap_or((time, "24000"));
                assert_eq!(bottom, "24000");
                assert_eq!(top.parse::<i64>().unwrap() % 1001, 0, "{time}");
            }
        }
    }
    let place = format!("{DRIVE}/V%C3%ADdeos%20de%20Ana/toma%20%26%20%22uno%22.mov");
    assert!(text.contains(&format!("file:///{place}")), "{text}");
}

#[test]
fn an_edl_follows_the_columns_of_cmx3600_and_comes_back() {
    let Sample { timeline, assets } = sample(canvas(25, 1));
    let mut montage = taken("Escena", &timeline, &assets);
    let text = written(ExchangeKindDto::Edl, &mut montage).unwrap();
    let lines: Vec<_> = text.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(lines[0], "TITLE: Escena");
    assert_eq!(lines[1], "FCM: NON-DROP FRAME");
    assert_eq!(
        lines[2],
        "001  TOMAUNO  B     C        00:00:00:24 00:00:02:22 01:00:00:00 01:00:01:23"
    );
    assert_eq!(lines[3], "* FROM CLIP NAME: toma & \"uno\".mov");
    assert!(lines.contains(&"M2   DOS      050.0                00:00:00:00"));
    let lost: Vec<_> = montage
        .losses
        .listed()
        .iter()
        .map(|loss| loss.kind)
        .collect();
    for kind in [LossKindDto::Tracks, LossKindDto::SoundLevels] {
        assert!(lost.contains(&kind), "{lost:?}");
    }
    let rate = FrameRate::new(25, 1).unwrap();
    let back = read(ExchangeKindDto::Edl, &text, rate).unwrap();
    let (again, _) = imported(&back, &assets);
    let main = |timeline: &Timeline| -> Vec<_> {
        let first = places(timeline).into_iter().filter(|place| place.1 == 0);
        first
            .map(|place| (place.0, place.2, place.3, place.4))
            .collect()
    };
    assert_eq!(main(&again), main(&timeline));
}

#[test]
fn drop_frame_timecode_counts_real_frames() {
    let text = "TITLE: X\nFCM: DROP FRAME\n\
        001  A001     V     C        00:00:59;28 00:01:00;02 01:00:00;00 01:00:00;02\n\
        * FROM CLIP NAME: a.mov\n";
    let rate = FrameRate::new(30_000, 1001).unwrap();
    let montage = read(ExchangeKindDto::Edl, text, rate).unwrap();
    let cut = &montage.lanes[0].cuts[0];
    assert_eq!(rate.nearest_frame(cut.source_start), 1798);
    assert_eq!(rate.nearest_frame(cut.duration), 2);
}

#[test]
fn a_dissolve_and_a_reversed_clip_of_an_edl_are_reported() {
    let text = "TITLE: X\n\
        001  A001 V C 00:00:00:00 00:00:01:00 01:00:00:00 01:00:01:00\n\
        002  A001 V C 00:00:01:00 00:00:01:00 01:00:01:00 01:00:01:00\n\
        002  A002 V D 010 00:00:05:00 00:00:06:00 01:00:01:00 01:00:02:00\n\
        * FROM CLIP NAME: uno.mov\n* TO CLIP NAME: dos.mov\n\
        003  A003 V C 00:00:05:00 00:00:06:00 01:00:02:00 01:00:03:00\n\
        M2   A003 -025.0 00:00:05:00\n";
    let montage = read(ExchangeKindDto::Edl, text, FrameRate::FPS_30).unwrap();
    let names: Vec<_> = montage.media.iter().map(|medium| &medium.name).collect();
    assert_eq!(names, ["A001", "dos.mov", "A003"]);
    let lost: Vec<_> = montage
        .losses
        .listed()
        .iter()
        .map(|loss| loss.kind)
        .collect();
    assert_eq!(lost, [LossKindDto::Reversed, LossKindDto::Transitions]);
}

fn wrapped(spine: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><!DOCTYPE fcpxml><fcpxml version=\"1.10\"><resources>\
        <format id=\"r1\" frameDuration=\"1001/24000s\" width=\"3840\" height=\"1608\"/>\
        <asset id=\"r2\" name=\"A\" start=\"86400/24s\" duration=\"60s\" hasVideo=\"1\" hasAudio=\"1\">\
        <media-rep src=\"file://localhost/Volumes/Rodaje/..%2F..%2Fetc/toma%201.mov\"/></asset></resources>\
        <library><event><project name=\"P\"><sequence format=\"r1\" tcStart=\"3600s\"><spine>{spine}</spine>\
        </sequence></project></event></library></fcpxml>"
    )
}

#[test]
fn a_connected_clip_a_storyline_and_a_source_timecode_are_placed_right() {
    let text = wrapped(
        "<asset-clip ref=\"r2\" offset=\"3600s\" start=\"3610s\" duration=\"4s\" name=\"uno\">\
         <asset-clip ref=\"r2\" lane=\"1\" offset=\"3611s\" start=\"3600s\" duration=\"2s\" srcEnable=\"video\"/>\
         <spine lane=\"-1\" offset=\"3612s\"><gap duration=\"1s\"/><asset-clip ref=\"r2\" start=\"3605s\" duration=\"1s\" srcEnable=\"audio\"/></spine>\
         <marker start=\"3612s\" value=\"Aquí\"/></asset-clip>\
         <transition duration=\"1s\"/><ref-clip ref=\"r9\" duration=\"3s\"/>\
         <clip duration=\"2s\" start=\"5s\"><video ref=\"r2\" offset=\"0s\" start=\"3620s\" duration=\"60s\"><audio lane=\"-1\" ref=\"r2\" offset=\"3620s\" start=\"3620s\" duration=\"60s\"/></video></clip>",
    );
    let montage = read(ExchangeKindDto::Fcpxml, &text, FrameRate::FPS_30).unwrap();
    assert_eq!(montage.media[0].name, "toma 1.mov");
    assert_eq!(montage.size, Some((3840, 1608)));
    assert_eq!(
        montage.markers,
        [(TimeCode::from_millis(2000), "Aquí".into())]
    );
    let seconds =
        |cut: &Cut| [cut.start, cut.duration, cut.source_start].map(|time| time.as_millis() / 1000);
    let lanes: Vec<_> = montage
        .lanes
        .iter()
        .map(|lane| {
            (
                lane.number,
                lane.cuts.iter().map(seconds).collect::<Vec<_>>(),
            )
        })
        .collect();
    let expected = [
        (-1, vec![[3, 1, 5]]),
        (0, vec![[0, 4, 10], [7, 2, 25]]),
        (1, vec![[1, 2, 0]]),
    ];
    assert_eq!(lanes, expected);
    let main = &montage.lanes[1].cuts[1];
    assert!(main.has_picture && main.has_sound);
    let lost: Vec<_> = montage
        .losses
        .listed()
        .iter()
        .map(|loss| loss.kind)
        .collect();
    assert_eq!(lost, [LossKindDto::Transitions, LossKindDto::Unsupported]);
}

#[test]
fn hostile_xml_is_refused_without_running_out_of_memory() {
    let bomb = "<?xml version=\"1.0\"?><!DOCTYPE fcpxml [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;\">]><fcpxml>&b;</fcpxml>";
    let outside =
        "<!DOCTYPE fcpxml [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><fcpxml>&x;</fcpxml>";
    let deep = format!(
        "{}{}",
        "<spine lane=\"1\">".repeat(100),
        "</spine>".repeat(100)
    );
    let deep = wrapped(&format!("<gap duration=\"1s\">{deep}</gap>"));
    let endless = "<a>".repeat(400_000);
    let far = wrapped("<gap duration=\"99999999999999999s\"/>");
    for hostile in [
        bomb, outside, &deep, &endless, &far, "", "TITLE: x", "<html/>",
    ] {
        let result = read(ExchangeKindDto::Fcpxml, hostile, FrameRate::FPS_30);
        assert!(result.is_err(), "{}", &hostile[..hostile.len().min(80)]);
    }
    let many = "001 A V C 00:00:00:00 00:00:00:01 00:00:00:00 00:00:00:01\n".repeat(MOST_CLIPS + 1);
    assert!(read(ExchangeKindDto::Edl, &many, FrameRate::FPS_30).is_err());
}

#[test]
fn a_part_outside_the_file_is_shortened_and_hours_of_timecode_are_removed() {
    let medium = Medium {
        name: "a.mov".into(),
        place: PathBuf::new(),
        start: TimeCode::ZERO,
        duration: None,
        size: None,
        rate: None,
        has_picture: true,
        has_sound: false,
    };
    let cut = |start: i64, from: i64| Cut {
        shown: Shown::Medium(0),
        name: String::new(),
        start: TimeCode::from_millis(start),
        duration: TimeCode::from_millis(4000),
        source_start: TimeCode::from_millis(from),
        speed: Speed::NORMAL,
        enabled: true,
        has_picture: true,
        has_sound: true,
        fills: true,
        gain_db: 0.0,
    };
    let assets = [asset("a.mov", 10, MediaKind::Video)];
    let montage = |from: [i64; 2]| Montage {
        media: vec![medium.clone()],
        lanes: vec![super::montage::Lane {
            number: 0,
            cuts: vec![cut(0, from[0]), cut(2000, from[1])],
        }],
        ..Montage::default()
    };
    let (timeline, losses) = imported(&montage([3_600_000, 3_605_000]), &assets);
    let sources: Vec<_> = places(&timeline).iter().map(|place| place.3[2]).collect();
    assert_eq!(sources, [0, 5000, 0, 5000]);
    let kinds: Vec<_> = losses.iter().map(|loss| loss.kind).collect();
    assert_eq!(kinds, [LossKindDto::MovedByTimecode, LossKindDto::Overlaps]);
    let (timeline, losses) = imported(&montage([8000, 50_000]), &assets);
    assert_eq!(places(&timeline)[0].3[1], 2000);
    assert_eq!(losses[0].kind, LossKindDto::OutsideMedia);
    assert_eq!(losses[0].count, 2);
}

#[test]
fn thousands_of_clips_at_the_same_moment_do_not_fill_the_screen_with_tracks() {
    let title = Cut {
        shown: Shown::Title("Hola".into()),
        name: String::new(),
        start: TimeCode::ZERO,
        duration: TimeCode::from_millis(1000),
        source_start: TimeCode::ZERO,
        speed: Speed::NORMAL,
        enabled: true,
        has_picture: true,
        has_sound: false,
        fills: true,
        gain_db: 0.0,
    };
    let montage = Montage {
        lanes: vec![super::montage::Lane {
            number: 0,
            cuts: vec![title; 4000],
        }],
        ..Montage::default()
    };
    let (timeline, losses) = imported(&montage, &[]);
    assert_eq!(timeline.tracks().len(), 100);
    let left = losses.iter().find(|loss| loss.kind == LossKindDto::Tracks);
    assert_eq!(left.unwrap().count, 3900);
}

#[test]
fn clips_of_another_speed_leave_with_their_mean_one_and_are_reported() {
    let Sample { timeline, assets } = sample(canvas(24, 1));
    let clip = timeline.tracks()[0].clips[0].id;
    let paced = |pace| {
        let command = EditCommand::SetPace {
            clip,
            speed: Speed::NORMAL,
            pace,
            ripple: true,
        };
        let changed = edited(&timeline, &[command], &assets);
        let montage = taken("Escena", &changed, &assets);
        let shown = changed.clip(clip).unwrap().1.clone();
        (shown, montage)
    };
    let (_, back) = paced(domain::Pace {
        direction: domain::Direction::Backward,
        ..domain::Pace::default()
    });
    let kinds = |montage: &Montage| -> Vec<_> {
        let losses = montage.losses.listed();
        losses.into_iter().map(|loss| loss.kind).collect()
    };
    assert!(kinds(&back).contains(&LossKindDto::Reversed));
    assert_eq!(back.lanes[0].cuts[0].speed, Speed::NORMAL);
    let fast = domain::Animated::Keyframes(vec![domain::Keyframe {
        at: TimeCode::ZERO,
        value: 2.0,
        easing: domain::Easing::Linear,
    }]);
    let (shown, ramped) = paced(domain::Pace {
        ramp: Some(fast),
        keep_pitch: true,
        ..domain::Pace::default()
    });
    assert!(kinds(&ramped).contains(&LossKindDto::SpeedChanges));
    assert!(kinds(&ramped).contains(&LossKindDto::KeptPitch));
    let cut = &ramped.lanes[0].cuts[0];
    assert_eq!(cut.speed.num(), 2 * cut.speed.den());
    assert_eq!(cut.duration, shown.duration);
    assert!(cut.has_sound);
}

#[test]
fn the_sound_effects_of_clips_and_tracks_stay_behind_and_are_reported() {
    let Sample { timeline, assets } = sample(canvas(24, 1));
    let worked = |timeline: &Timeline| {
        let losses = taken("Escena", timeline, &assets).losses.listed();
        let mut found = losses.iter();
        found
            .find(|loss| loss.kind == LossKindDto::SoundEffects)
            .map_or(0, |loss| loss.count)
    };
    assert_eq!(worked(&timeline), 0);
    let effects = domain::SoundEffects {
        pan: 0.5,
        ..domain::SoundEffects::default()
    };
    let mut tracks = timeline.tracks().iter();
    let track = tracks
        .find(|track| track.kind == TrackKind::Audio && !track.clips.is_empty())
        .unwrap();
    let on_track = EditCommand::SetTrackState {
        id: track.id,
        state: domain::TrackState {
            effects,
            ..track.state
        },
    };
    let on_clip = EditCommand::SetSound {
        clip: track.clips[0].id,
        sound: domain::Sound {
            effects,
            ..track.clips[0].sound.clone()
        },
    };
    let one = edited(&timeline, &[on_track], &assets);
    assert_eq!(worked(&one), 1);
    assert_eq!(worked(&edited(&one, &[on_clip], &assets)), 2);
}
