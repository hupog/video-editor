use super::*;
use contracts::{
    AttributeGroup, BlendDto, ColorService, EffectChangeDto, EffectKindDto, LimitDto, MontageDto,
    MontageService, PickedByDto, RatePointDto, SoundEffectDto, SoundEffectsDto, StartSetDto,
    TintDto, ToolViewDto, ToolboxService, TransitionDto, TransitionStyle, VersionDto,
};

const SECOND: i64 = contracts::TICKS_PER_SECOND;

async fn edited(setup: &Setup, commands: Vec<TimelineCommandDto>) -> Arc<TimelineDto> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let result = setup.core.apply(setup.project, revision, commands).await;
    result.unwrap()
}

async fn draft(more: Vec<Vec<(&'static str, Value)>>) -> (Setup, Arc<TimelineDto>) {
    let mut turns = vec![vec![
        clip("c1", 0, 2000),
        clip("c2", 10_000, 14_000),
        clip("c3", 30_000, 33_000),
        done(),
    ]];
    turns.extend(more);
    let setup = setup(Script::new(false, turns)).await;
    let brief = BriefDto {
        max_seconds: 30,
        ..brief()
    };
    let job = setup.core.generate_draft(setup.project, brief);
    let state = finish(&setup.core, job.await.unwrap()).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    (setup, timeline)
}

fn pictures(timeline: &TimelineDto) -> Vec<(i64, i64)> {
    clips(timeline, TrackType::Video)
        .iter()
        .filter(|clip| matches!(clip.kind, ClipKind::Asset { .. }))
        .map(|clip| {
            (
                clip.start_ticks * 1000 / SECOND,
                clip.duration_ticks * 1000 / SECOND,
            )
        })
        .collect()
}

fn glowing(clip: Uuid) -> Vec<TimelineCommandDto> {
    let change = EffectChangeDto::Add {
        kind: EffectKindDto::Glow,
    };
    let blend = BlendDto::Screen;
    vec![
        TimelineCommandDto::ChangeEffects { clip, change },
        TimelineCommandDto::SetBlend { clip, blend },
    ]
}

#[tokio::test]
async fn only_the_chosen_settings_reach_the_other_clips() {
    let (setup, before) = draft(Vec::new()).await;
    let ids: Vec<_> = clips(&before, TrackType::Video)
        .iter()
        .map(|clip| clip.id)
        .collect();
    let sounds: Vec<_> = clips(&before, TrackType::Audio)
        .iter()
        .map(|clip| clip.id)
        .collect();
    let look = LookDto {
        scale: 1.7,
        ..LookDto::default()
    };
    let volume = VolumeDto {
        gain_db: -9.0,
        effects: SoundEffectsDto::default().with(SoundEffectDto::Reverb, true),
        ..VolumeDto::default()
    };
    let styled = edited(
        &setup,
        vec![
            TimelineCommandDto::SetLook { clip: ids[0], look },
            TimelineCommandDto::SetVolume {
                clip: sounds[0],
                volume,
            },
            TimelineCommandDto::SetSpeed {
                clip: ids[0],
                percent: 200.0,
            },
            TimelineCommandDto::SetTransition {
                clip: ids[0],
                transition: Some(TransitionDto {
                    style: TransitionStyle::Dissolve,
                    duration_ticks: SECOND / 2,
                    curve: contracts::Curve::Linear,
                }),
            },
        ],
    )
    .await;
    let dressed = edited(&setup, glowing(ids[0])).await;
    let source = clips(&dressed, TrackType::Video)[0].clone();
    let content = setup.core.copy(setup.project, vec![ids[0]]).await.unwrap();
    let paste = |groups: Vec<AttributeGroup>| {
        MontageDto::PasteAttributes {
            content: content.clone(),
            clips: vec![ids[1], ids[2]],
            groups,
        }
        .into()
    };
    let pasted = edited(
        &setup,
        vec![paste(vec![AttributeGroup::Picture, AttributeGroup::Sound])],
    )
    .await;
    let effects = edited(&setup, vec![paste(vec![AttributeGroup::Effects])]).await;
    let dressed = clips(&effects, TrackType::Video)[1];
    assert_eq!(dressed.effects[0].kind, EffectKindDto::Glow);
    assert_ne!(dressed.effects[0].id, source.effects[0].id);
    assert_eq!(dressed.blend, BlendDto::Screen);
    setup.core.undo(setup.project).await.unwrap();
    for index in [1, 2] {
        let clip = clips(&pasted, TrackType::Video)[index];
        assert!((clip.look.scale - 1.7).abs() < 1e-4);
        assert!((clip.speed_percent - 100.0).abs() < 1e-3);
        assert_eq!(clip.transition, None);
        let sound = clips(&pasted, TrackType::Audio)[index];
        assert!((sound.volume.gain_db + 9.0).abs() < 1e-4);
        assert_eq!(sound.volume.effects, volume.effects);
    }
    let faster = edited(&setup, vec![paste(vec![AttributeGroup::Speed])]).await;
    assert_eq!(pictures(&faster), [(0, 1000), (1000, 2000), (3000, 1500)]);
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, pasted.tracks);

    let clear = MontageDto::ClearAttributes {
        clips: vec![ids[0]],
        groups: AttributeGroup::ALL.to_vec(),
    };
    let cleared = edited(&setup, vec![clear.into()]).await;
    let first = clips(&cleared, TrackType::Video)[0];
    assert_eq!(first.look, LookDto::default());
    let sound = clips(&cleared, TrackType::Audio)[0];
    assert!(sound.volume.effects.is_untouched());
    assert_eq!(first.transition, None);
    assert!(first.effects.is_empty() && first.blend == BlendDto::Normal);
    assert_eq!(first.duration_ticks, 2 * SECOND);
    assert_ne!(styled.tracks, cleared.tracks);
}

#[tokio::test]
async fn a_ramp_is_set_point_by_point_and_pasted_in_proportion() {
    let (setup, before) = draft(Vec::new()).await;
    let ids: Vec<_> = clips(&before, TrackType::Video)
        .iter()
        .map(|clip| clip.id)
        .collect();
    let point = |at_ticks, percent| {
        MontageDto::SetRatePoint {
            clip: ids[1],
            point: RatePointDto {
                at_ticks,
                percent,
                curve: Curve::Hold,
            },
        }
        .into()
    };
    let ramped = edited(&setup, vec![point(0, 100.0), point(2 * SECOND, 50.0)]).await;
    assert_eq!(pictures(&ramped), [(0, 2000), (2000, 6000), (8000, 3000)]);
    assert_eq!(clips(&ramped, TrackType::Video)[1].details.ramp.len(), 2);
    assert_eq!(
        clips(&ramped, TrackType::Audio)[1].details.ramp,
        clips(&ramped, TrackType::Video)[1].details.ramp
    );
    let content = setup.core.copy(setup.project, vec![ids[1]]).await.unwrap();
    let paste = MontageDto::PasteAttributes {
        content,
        clips: vec![ids[0]],
        groups: vec![AttributeGroup::Speed],
    };
    let pasted = edited(&setup, vec![paste.into()]).await;
    assert_eq!(pictures(&pasted)[0], (0, 3000));
    let remove = MontageDto::SetRamp {
        clip: ids[1],
        points: Vec::new(),
    };
    let level = edited(&setup, vec![remove.into()]).await;
    assert_eq!(pictures(&level)[1], (3000, 4000));
    let fit = MontageDto::FitDuration {
        clip: ids[1],
        duration_ticks: 5 * SECOND,
    };
    let fitted = edited(&setup, vec![fit.into()]).await;
    assert_eq!(pictures(&fitted)[1], (3000, 5000));
    let wrong = MontageDto::FitDuration {
        clip: ids[1],
        duration_ticks: 500 * SECOND,
    };
    let revision = fitted.revision;
    let refused = setup
        .core
        .apply(setup.project, revision, vec![wrong.into()])
        .await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
}

#[tokio::test]
async fn a_clip_is_replaced_with_its_captions_and_found_in_its_source() {
    let (setup, before) = draft(Vec::new()).await;
    let second = clips(&before, TrackType::Video)[1];
    let ClipKind::Asset { asset_id, .. } = second.kind else {
        panic!("the clip plays media");
    };
    let id = second.id;
    let at = second.start_ticks + SECOND;
    let moment = setup
        .core
        .source_moment(setup.project, id, at)
        .await
        .unwrap();
    assert_eq!((moment.id, moment.at_ticks), (asset_id, 11 * SECOND));
    let uses = setup
        .core
        .moments_of(setup.project, asset_id, moment.at_ticks)
        .await
        .unwrap();
    assert!(uses.iter().any(|use_| use_.id == id && use_.at_ticks == at));
    let replace = MontageDto::Replace {
        clip: id,
        asset: asset_id,
        source_start_ticks: 40 * SECOND,
    };
    let after = edited(&setup, vec![replace.into()]).await;
    assert_eq!(pictures(&after), pictures(&before));
    for kind in [TrackType::Video, TrackType::Audio] {
        assert!(matches!(
            clips(&after, kind)[1].kind,
            ClipKind::Asset { source_start_ticks, .. } if source_start_ticks == 40 * SECOND
        ));
    }
}

#[tokio::test]
async fn versions_are_saved_listed_opened_and_the_present_one_is_not_lost() {
    let (setup, before) = draft(Vec::new()).await;
    let project = setup.project;
    let saved = setup
        .core
        .save_version(project, " Larga ".into())
        .await
        .unwrap();
    assert_eq!(saved.name, "Larga");
    assert_eq!(saved.duration_ticks, before.duration_ticks);
    let first = clips(&before, TrackType::Video)[0].id;
    let short = edited(
        &setup,
        vec![TimelineCommandDto::RemoveClips {
            clips: vec![first],
            ripple: true,
        }],
    )
    .await;
    let other = setup
        .core
        .save_version(project, "Corta".into())
        .await
        .unwrap();
    let known = setup.core.versions(project).await.unwrap();
    assert_eq!(known, [other.clone(), saved.clone()]);
    let opened = setup.core.open_version(project, saved.id).await.unwrap();
    assert_eq!(opened.tracks, before.tracks);
    let undone = setup.core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, short.tracks);
    setup.core.forget_version(project, other.id).await.unwrap();
    assert_eq!(setup.core.versions(project).await.unwrap(), [saved]);
    assert!(setup.core.open_version(project, other.id).await.is_err());
    assert!(setup.core.save_version(project, "  ".into()).await.is_err());
}

#[tokio::test]
async fn a_copy_of_the_project_is_independent() {
    let (setup, before) = draft(Vec::new()).await;
    let copy = setup
        .core
        .duplicate(setup.project, "Copia".into())
        .await
        .unwrap();
    assert_ne!(copy.id, setup.project);
    let timeline = setup.core.snapshot(copy.id).await.unwrap();
    assert_eq!(timeline.tracks, before.tracks);
    assert_eq!(
        setup.core.assets(copy.id).await.unwrap(),
        setup.core.assets(setup.project).await.unwrap()
    );
    let first = clips(&timeline, TrackType::Video)[0].id;
    let remove = TimelineCommandDto::RemoveClips {
        clips: vec![first],
        ripple: true,
    };
    setup
        .core
        .apply(copy.id, timeline.revision, vec![remove])
        .await
        .unwrap();
    let original = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(original.tracks, before.tracks);
}

#[tokio::test]
async fn a_copy_keeps_the_chosen_tools_the_stills_and_the_versions() {
    let (setup, before) = draft(Vec::new()).await;
    let (core, project) = (&setup.core, setup.project);
    let mut view = ToolViewDto::of(StartSetDto::Basic, PickedByDto::User);
    view.shown.insert("clip.nest".into());
    core.save_tool_view(project, view).await.unwrap();
    core.save_still(project, "Frío".into(), SECOND)
        .await
        .unwrap();
    for name in ["Larga", "Corta"] {
        core.save_version(project, name.into()).await.unwrap();
    }
    let copy = core.duplicate(project, "Copia".into()).await.unwrap().id;
    assert_eq!(
        core.tool_view(copy).await.unwrap(),
        core.tool_view(project).await.unwrap()
    );
    assert_eq!(
        core.stills(copy).await.unwrap(),
        core.stills(project).await.unwrap()
    );
    let named = |known: &[VersionDto]| -> Vec<_> {
        let shown = known.iter().map(|own| (own.name.clone(), own.saved_ms));
        shown.collect()
    };
    let own = core.versions(project).await.unwrap();
    let copied = core.versions(copy).await.unwrap();
    assert_eq!(named(&copied), named(&own));
    for version in own {
        core.forget_version(project, version.id).await.unwrap();
    }
    let opened = core.open_version(copy, copied[0].id).await.unwrap();
    assert_eq!(opened.tracks, before.tracks);
}

fn protected(before: &TimelineDto, after: &TimelineDto, changed: &[Uuid], end: i64) {
    let all = |timeline: &TimelineDto| -> Vec<ClipDto> {
        let clips = timeline.tracks.iter().flat_map(|track| &track.clips);
        clips.cloned().collect()
    };
    let now = all(after);
    for clip in all(before) {
        if changed.contains(&clip.id) {
            continue;
        }
        let found = now.iter().find(|own| own.id == clip.id).unwrap();
        if clip.start_ticks < end {
            assert_eq!(*found, clip);
        } else {
            let start_ticks = clip.start_ticks;
            assert_eq!(
                ClipDto {
                    start_ticks,
                    ..found.clone()
                },
                clip
            );
        }
    }
}

#[tokio::test]
async fn the_assistant_only_changes_the_chosen_clips() {
    let trespass = vec![
        ("remove_clip", json!({"ref": "c1"})),
        ("set_caption_style", json!({"style": "karaoke"})),
        ("arrange", json!({"action": "follow_face", "refs": ["c1"]})),
        ("set_effect", json!({"ref": "c1", "effect": "glow"})),
        ("arrange", json!({"action": "format_square"})),
        ("set_track", json!({"track": "t1", "hidden": true})),
        (
            "arrange",
            json!({"action": "extract", "at_ms": 0, "until_ms": 1000}),
        ),
    ];
    let allowed = vec![
        (
            "trim_clip",
            json!({"ref": "c2", "source_in_ms": 10_000, "source_out_ms": 12_000}),
        ),
        (
            "set_zoom",
            json!({"ref": "c2", "start_percent": 150, "end_percent": 150}),
        ),
        clip("extra", 40_000, 42_000),
    ];
    let (setup, before) = draft(vec![trespass, allowed, vec![done()]]).await;
    let chosen = clips(&before, TrackType::Video)[1].id;
    let limit = LimitDto::Clips(vec![chosen]);
    let request = AiRequestDto::ChangeWithin {
        request: "más corto".into(),
        limit: limit.clone(),
    };
    let sent = setup
        .core
        .preview_outbound(setup.project, request)
        .await
        .unwrap();
    assert!(
        sent.contains("Only a part of the edit can change: c2."),
        "{sent}"
    );
    let job = setup
        .core
        .refine_within(setup.project, "más corto".into(), limit)
        .await
        .unwrap();
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let after = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(
        pictures(&after),
        [(0, 2000), (2000, 2000), (4000, 2000), (6000, 3000)]
    );
    let (start, end) = (2 * SECOND, 6 * SECOND);
    let own: Vec<_> = before
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| start <= clip.start_ticks && clip.start_ticks < end)
        .map(|clip| clip.id)
        .collect();
    protected(&before, &after, &own, end);
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, before.tracks);
}

#[tokio::test]
async fn a_range_is_cut_out_and_nothing_else_changes() {
    let freeze = vec![(
        "arrange",
        json!({"action": "freeze", "refs": ["c3"], "at_ms": 4000, "until_ms": 5000}),
    )];
    let (setup, before) = draft(vec![freeze, vec![done()], vec![done()], vec![done()]]).await;
    let limit = LimitDto::Range {
        start_ticks: 3 * SECOND,
        end_ticks: 5 * SECOND,
    };
    let job = setup
        .core
        .refine_within(setup.project, "congela".into(), limit.clone())
        .await
        .unwrap();
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let after = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(
        pictures(&after),
        [
            (0, 2000),
            (2000, 1000),
            (3000, 1000),
            (4000, 1000),
            (5000, 1000),
            (6000, 1000),
            (7000, 3000)
        ]
    );
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, before.tracks);
    let job = setup
        .core
        .refine_within(setup.project, "nada".into(), limit)
        .await
        .unwrap();
    finish(&setup.core, job).await;
    let same = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(same.tracks, before.tracks);
}

#[tokio::test]
async fn the_assistant_uses_the_new_editing_tools() {
    let turn = vec![
        (
            "arrange",
            json!({"action": "split", "refs": ["c2"], "at_ms": 4000}),
        ),
        (
            "set_playback",
            json!({"ref": "c1", "speed_percent": 200, "backwards": true}),
        ),
        (
            "set_playback",
            json!({"ref": "c3", "duration_ms": 6000, "keep_pitch": true}),
        ),
        (
            "arrange",
            json!({"action": "label", "refs": ["c3"], "text": "Cierre", "color": "green"}),
        ),
        (
            "arrange",
            json!({"action": "add_marker", "at_ms": 500, "text": "Gancho", "note": "más fuerte", "color": "red"}),
        ),
        ("arrange", json!({"action": "group", "refs": ["c1", "c3"]})),
        (
            "copy_settings",
            json!({"from_ref": "", "to_refs": ["c1"], "settings": ["speed"]}),
        ),
        (
            "set_playback",
            json!({"ref": "c2", "ramp": [
            {"at_ms": 2000, "percent": 100}, {"at_ms": 3000, "percent": 50}]}),
        ),
        (
            "replace_media",
            json!({"ref": "c3", "asset_ref": "a1", "source_in_ms": 20_000}),
        ),
        ("arrange", json!({"action": "close_all_gaps"})),
    ];
    let (setup, _) = draft(vec![turn, vec![done()], vec![done()]]).await;
    let job = setup
        .core
        .refine(setup.project, "todo".into())
        .await
        .unwrap();
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let after = setup.core.snapshot(setup.project).await.unwrap();
    let shown = clips(&after, TrackType::Video);
    assert_eq!(shown.len(), 4);
    assert!(!shown[0].details.backward);
    assert_eq!(shown[1].details.ramp.len(), 2);
    let last = shown[3];
    assert_eq!(last.details.name.as_deref(), Some("Cierre"));
    assert_eq!(last.details.tint, Some(TintDto::Green));
    assert!(last.details.keep_pitch && last.details.group.is_some());
    assert_eq!(last.details.group, shown[0].details.group);
    assert_eq!(after.markers[0].label, "Gancho");
    assert_eq!(after.markers[0].tint, Some(TintDto::Red));
}

#[tokio::test]
async fn a_clip_is_cut_by_the_shots_of_its_recording() {
    let setup = setup(Script::new(true, vec![])).await;
    let path = setup.folder.path().join("finished.mp4");
    std::fs::write(&path, b"finished").unwrap();
    let path = path.to_string_lossy().into_owned();
    let job = setup.core.import(setup.project, vec![path]).await.unwrap();
    finish(&setup.core, job).await;
    let assets = setup.core.assets(setup.project).await.unwrap();
    let asset = assets
        .iter()
        .find(|asset| asset.path.ends_with("finished.mp4"))
        .unwrap()
        .id;
    let job = setup.core.analyze(setup.project, asset).await.unwrap();
    finish(&setup.core, job).await;
    let place = |from: i64, at: i64| TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: from * SECOND,
        duration_ticks: 30 * SECOND,
        track: None,
        at_ticks: at * SECOND,
        mode: PlaceMode::Overwrite,
    };
    let placed = edited(&setup, vec![place(15, 1), place(0, 40)]).await;
    let ids: Vec<_> = clips(&placed, TrackType::Video)
        .iter()
        .map(|clip| clip.id)
        .collect();
    let fast = TimelineCommandDto::SetSpeed {
        clip: ids[0],
        percent: 200.0,
    };
    edited(&setup, vec![fast]).await;
    let cut = setup
        .core
        .split_scenes(setup.project, ids[0])
        .await
        .unwrap();
    assert_eq!(
        pictures(&cut)[..3],
        [(1000, 2500), (3500, 10_000), (13_500, 2500)]
    );
    assert_eq!(clips(&cut, TrackType::Audio).len(), 4);
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(pictures(&undone).len(), 2);
}

#[tokio::test]
async fn the_color_steps_and_the_design_of_a_clip_are_pasted_too() {
    let (setup, before) = draft(Vec::new()).await;
    let first = clips(&before, TrackType::Video)[0].id;
    let second = clips(&before, TrackType::Video)[1].id;
    let title = |text: &str, at_ticks| TimelineCommandDto::PlaceTitle {
        text: text.into(),
        at_ticks,
        duration_ticks: SECOND,
    };
    let change = |change| TimelineCommandDto::ChangeColor {
        clips: vec![first],
        change,
    };
    let step = contracts::ColorStepDto::default();
    let commands = vec![
        change(contracts::ColorChangeDto::Steps {
            steps: vec![step.clone()],
        }),
        change(contracts::ColorChangeDto::SetCamera {
            camera: contracts::CameraLogDto::SLog3,
        }),
        title("Uno", 0),
        title("Dos", 3 * SECOND),
    ];
    let styled = edited(&setup, commands).await;
    let titles = || -> Vec<ClipDto> {
        let all = styled.tracks.iter().flat_map(|track| &track.clips);
        let titles = all.filter(|clip| matches!(clip.kind, ClipKind::Title { .. }));
        titles.cloned().collect()
    };
    let moves = TimelineCommandDto::SetMotion {
        clip: titles()[0].id,
        entrance: Some(contracts::MotionDto {
            kind: contracts::MotionKindDto::Fade,
            duration_ticks: SECOND / 4,
        }),
        exit: None,
        whole_track: false,
    };
    edited(&setup, vec![moves]).await;
    for (from, to, group) in [
        (first, second, AttributeGroup::Color),
        (titles()[0].id, titles()[1].id, AttributeGroup::Design),
    ] {
        let content = setup.core.copy(setup.project, vec![from]).await.unwrap();
        let paste = MontageDto::PasteAttributes {
            content,
            clips: vec![to],
            groups: vec![group],
        };
        edited(&setup, vec![paste.into()]).await;
    }
    let after = setup.core.snapshot(setup.project).await.unwrap();
    let find = |id| {
        let mut all = after.tracks.iter().flat_map(|track| &track.clips);
        all.find(|clip| clip.id == id).unwrap()
    };
    let graded = find(second);
    assert_eq!(graded.camera, contracts::CameraLogDto::SLog3);
    assert_eq!(graded.color_steps.len(), 1);
    assert_ne!(graded.color_steps[0].id, step.id);
    let dressed = find(titles()[1].id);
    assert_eq!(
        dressed.graphic.entrance,
        find(titles()[0].id).graphic.entrance
    );
    assert!(dressed.graphic.entrance.is_some());
    assert_eq!(dressed.kind, titles()[1].kind);
}
