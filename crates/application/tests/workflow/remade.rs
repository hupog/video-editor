use super::*;
use contracts::{
    ColorChangeDto, ColorDto, EffectChangeDto, MontageDto, ShapeDto, ShapeKindDto, SoundEffectsDto,
    TICKS_PER_SECOND, TrackDto, TransitionDto, TransitionStyle,
};

type Do = TimelineCommandDto;

const EVERY_KIND: [&str; 8] = [
    "video", "sound", "music", "sticker", "title", "caption", "layer", "shape",
];

fn at(action: &str, from: i64, until: i64, text: &str) -> (&'static str, Value) {
    (
        "arrange",
        json!({"action": action, "at_ms": from, "until_ms": until, "text": text}),
    )
}

fn a_draft_with_everything() -> Vec<(&'static str, Value)> {
    vec![
        clip("c1", 0, 4000),
        clip("c2", 10_000, 16_000),
        clip("c3", 30_000, 36_000),
        ("add_title", json!({"clip_ref": "c1", "text": "Gancho"})),
        (
            "set_text_design",
            json!({"refs": ["x1"], "entrance": "pop", "exit": "fade"}),
        ),
        ("set_caption_style", json!({"style": "karaoke"})),
        ("set_transition", json!({"ref": "c2", "style": "dissolve"})),
        ("set_effect", json!({"ref": "c1", "effect": "glow"})),
        (
            "adjust_clips",
            json!({"refs": ["c2"], "color": "Faded film", "blend": "screen", "changes": [
                {"property": "exposure", "value": [0.5]},
                {"property": "reverb", "value": [20.0, 1.2]},
                {"property": "scale", "value": [120.0], "at_ms": 0},
                {"property": "scale", "value": [150.0], "at_ms": 1000}]}),
        ),
        (
            "set_mask",
            json!({"ref": "c2", "shape": "ellipse", "follow_face": true}),
        ),
        ("set_music", json!({"asset_ref": "m1"})),
        at("add_sticker", 4500, 6500, "a2"),
        at("add_marker", 500, 0, "Aquí"),
        at("add_adjustment_layer", 7000, 9000, ""),
        at("add_arrow", 10_000, 12_000, ""),
        at("add_lower_third", 12_500, 0, "Ana\nDirectora"),
        at("add_counter", 6000, 0, "3 1"),
        at("add_credits", 0, 0, "Hecho por Ana"),
        at("add_progress_bar", 0, 0, ""),
        ("set_playback", json!({"ref": "c3", "speed_percent": 150})),
        (
            "arrange",
            json!({"action": "label", "refs": ["c3"], "text": "Cierre", "color": "green"}),
        ),
    ]
}

struct Known {
    song: Uuid,
    picture: Uuid,
}

impl Known {
    fn kind(&self, track: &TrackDto, clip: &ClipDto) -> &'static str {
        match &clip.kind {
            ClipKind::Asset { asset_id, .. } if *asset_id == self.song => "music",
            ClipKind::Asset { asset_id, .. } if *asset_id == self.picture => "sticker",
            ClipKind::Asset { .. } if track.kind == TrackType::Audio => "sound",
            ClipKind::Asset { .. } => "video",
            ClipKind::Title { .. } => "title",
            ClipKind::Caption { .. } => "caption",
            ClipKind::Adjustment => "layer",
            ClipKind::Shape { .. } => "shape",
            ClipKind::Nested { .. } => "nested",
        }
    }
}

fn edited(clip: &ClipDto, kind: &str) -> Do {
    let id = clip.id;
    match kind {
        "sound" | "music" => Do::SetVolume {
            clip: id,
            volume: VolumeDto {
                gain_db: -7.0,
                effects: SoundEffectsDto::default(),
                ..clip.volume
            },
        },
        "title" | "caption" => Do::SetText {
            clip: id,
            text: "Otro texto".into(),
        },
        "shape" => Do::SetShape {
            clip: id,
            shape: ShapeDto::new(ShapeKindDto::Ellipse),
        },
        "layer" => Do::SetColor {
            clip: id,
            color: ColorDto {
                exposure: -1.0,
                ..ColorDto::default()
            },
        },
        _ => Do::SetLook {
            clip: id,
            look: LookDto {
                scale: 2.0,
                ..LookDto::default()
            },
        },
    }
}

async fn tried(setup: &Setup, what: &str, commands: Vec<Do>) -> Arc<TimelineDto> {
    let before = setup.core.snapshot(setup.project).await.unwrap();
    let result = setup.core.apply(setup.project, before.revision, commands);
    let after = result
        .await
        .unwrap_or_else(|error| panic!("{what}: {error:?}"));
    assert!(
        after.tracks != before.tracks || after.markers != before.markers,
        "{what} changed nothing"
    );
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, before.tracks, "{what} is one step");
    after
}

async fn drafted() -> (Setup, Known) {
    let turns = vec![a_draft_with_everything(), vec![done()], vec![done()]];
    let setup = setup(Script::new(false, turns)).await;
    let assets = import(&setup, &["cat.png", "song.wav"]).await;
    let wanted = BriefDto {
        max_seconds: 60,
        ..brief()
    };
    let job = setup.core.generate_draft(setup.project, wanted).await;
    let state = finish(&setup.core, job.unwrap()).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let known = Known {
        picture: assets[0],
        song: assets[1],
    };
    (setup, known)
}

#[tokio::test]
async fn every_piece_of_a_draft_is_edited_moved_trimmed_divided_and_deleted_by_hand() {
    let (setup, known) = drafted().await;
    let draft = setup.core.snapshot(setup.project).await.unwrap();
    let frame = draft.frame_ticks;
    let mut kinds = Vec::new();
    for track in &draft.tracks {
        assert!(!track.locked, "{} is locked", track.name);
        for clip in &track.clips {
            let kind = known.kind(track, clip);
            kinds.push(kind);
            let what = |action| format!("{action} {kind} on {}", track.name);
            tried(&setup, &what("edit"), vec![edited(clip, kind)]).await;
            let moved = Do::Move {
                clips: vec![clip.id],
                delta_ticks: 30 * frame,
                track: None,
                mode: PlaceMode::Overwrite,
            };
            let after = tried(&setup, &what("move"), vec![moved]).await;
            let clips = after.tracks.iter().flat_map(|track| &track.clips);
            let start = clips.into_iter().find(|own| own.id == clip.id).unwrap();
            assert_eq!(start.start_ticks, clip.start_ticks + 30 * frame);
            let trim = Do::Trim {
                clip: clip.id,
                edge: ClipEdge::End,
                delta_ticks: -5 * frame,
                style: TrimStyle::Normal,
            };
            tried(&setup, &what("trim"), vec![trim]).await;
            let half = clip.duration_ticks / frame / 2 * frame;
            let split = Do::Split {
                clip: clip.id,
                at_ticks: clip.start_ticks + half,
            };
            tried(&setup, &what("split"), vec![split]).await;
            let remove = Do::RemoveClips {
                clips: vec![clip.id],
                ripple: false,
            };
            let after = tried(&setup, &what("delete"), vec![remove]).await;
            let clips = after.tracks.iter().flat_map(|track| &track.clips);
            assert!(clips.into_iter().all(|own| own.id != clip.id));
        }
    }
    for kind in EVERY_KIND {
        assert!(kinds.contains(&kind), "the draft has no {kind}: {kinds:?}");
    }
}

#[tokio::test]
async fn everything_that_a_draft_puts_on_a_clip_is_changed_and_taken_off_by_hand() {
    let (setup, _) = drafted().await;
    let draft = setup.core.snapshot(setup.project).await.unwrap();
    let find = |is_wanted: fn(&ClipDto) -> bool| {
        let clips = draft.tracks.iter().flat_map(|track| &track.clips);
        let mut clips = clips.into_iter();
        clips.find(|clip| is_wanted(clip)).unwrap()
    };
    let glowing = find(|clip| !clip.effects.is_empty());
    let effect = glowing.effects[0].id;
    let clip = glowing.id;
    for (what, change) in [
        (
            "effect off",
            EffectChangeDto::Enable {
                effect,
                enabled: false,
            },
        ),
        ("effect removed", EffectChangeDto::Remove { effect }),
    ] {
        tried(&setup, what, vec![Do::ChangeEffects { clip, change }]).await;
    }
    let second = find(|clip| clip.transition.is_some());
    let clip = second.id;
    assert!(second.mask.is_some() && !second.color_steps.is_empty());
    let wipe = TransitionDto {
        style: TransitionStyle::WipeLeft,
        duration_ticks: TICKS_PER_SECOND,
        curve: Curve::Linear,
    };
    let steps = Vec::new();
    let clips = vec![clip];
    let changes = [
        (
            "transition changed",
            Do::SetTransition {
                clip,
                transition: Some(wipe),
            },
        ),
        (
            "transition removed",
            Do::SetTransition {
                clip,
                transition: None,
            },
        ),
        ("mask removed", Do::SetMask { clip, mask: None }),
        (
            "colour steps removed",
            Do::ChangeColor {
                clips,
                change: ColorChangeDto::Steps { steps },
            },
        ),
        (
            "colour reset",
            Do::SetColor {
                clip,
                color: ColorDto::default(),
            },
        ),
        (
            "blend reset",
            Do::SetBlend {
                clip,
                blend: contracts::BlendDto::Normal,
            },
        ),
    ];
    for (what, change) in changes {
        tried(&setup, what, vec![change]).await;
    }
    let keyframe = second.keyframes[0];
    let removed = Do::RemoveKeyframe {
        clip,
        property: keyframe.property,
        at_ticks: keyframe.at_ticks,
    };
    tried(&setup, "keyframe removed", vec![removed]).await;
    let animated = find(|clip| clip.graphic.entrance.is_some());
    let still = Do::SetMotion {
        clip: animated.id,
        entrance: None,
        exit: None,
        whole_track: false,
    };
    tried(&setup, "animation removed", vec![still]).await;
    let sound = find(|clip| clip.volume.effects.reverb.is_some());
    let volume = VolumeDto::default();
    let clip = sound.id;
    tried(&setup, "sound reset", vec![Do::SetVolume { clip, volume }]).await;
}

#[tokio::test]
async fn a_marker_of_a_draft_is_moved_and_removed_by_hand() {
    let (setup, _) = drafted().await;
    let draft = setup.core.snapshot(setup.project).await.unwrap();
    let marker = draft.markers[0].id;
    let changed = MontageDto::SetMarker {
        marker,
        at_ticks: TICKS_PER_SECOND,
        label: "Allí".into(),
        note: String::new(),
        tint: None,
    };
    tried(&setup, "marker moved", vec![Do::Montage { edit: changed }]).await;
    tried(&setup, "marker removed", vec![Do::RemoveMarker { marker }]).await;
}

#[tokio::test]
async fn a_whole_draft_is_thrown_away_and_made_again_by_hand() {
    let (setup, _) = drafted().await;
    let (core, project) = (&setup.core, setup.project);
    let draft = core.snapshot(project).await.unwrap();
    let clips = draft.tracks.iter().flat_map(|track| &track.clips);
    let mut commands = vec![Do::RemoveClips {
        clips: clips.map(|clip| clip.id).collect(),
        ripple: false,
    }];
    let tracks = draft.tracks.iter();
    commands.extend(tracks.map(|track| Do::RemoveTrack { track: track.id }));
    let markers = draft.markers.iter();
    commands.extend(markers.map(|marker| Do::RemoveMarker { marker: marker.id }));
    let empty = core.apply(project, draft.revision, commands).await.unwrap();
    assert_eq!((empty.tracks.len(), empty.duration_ticks), (0, 0));
    assert_eq!(empty.markers, []);

    let asset = core.assets(project).await.unwrap()[0].id;
    let place = Do::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 5 * TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Overwrite,
    };
    let commands = vec![place, Do::CreateCaptions];
    let again = core.apply(project, empty.revision, commands).await.unwrap();
    assert_eq!(again.duration_ticks, 5 * TICKS_PER_SECOND);
    assert_eq!(super::clips(&again, TrackType::Caption).len(), 1);
}
