use super::*;
use contracts::{AttributeGroup, BlendDto, ColorDto, TransitionDto, TransitionStyle, VolumeDto};

const SECOND: i64 = contracts::TICKS_PER_SECOND;

async fn edited(setup: &Setup, commands: Vec<TimelineCommandDto>) -> Arc<TimelineDto> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let result = setup.core.apply(setup.project, revision, commands).await;
    result.unwrap()
}

async fn montage() -> (Setup, Arc<TimelineDto>) {
    let script = Script::new(
        false,
        vec![vec![
            clip("c1", 0, 2000),
            clip("c2", 10_000, 13_000),
            done(),
        ]],
    );
    let setup = setup(script).await;
    let job = setup.core.generate_draft(setup.project, brief());
    let state = finish(&setup.core, job.await.unwrap()).await;
    assert!(matches!(state, JobState::Succeeded { .. }));
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    (setup, timeline)
}

fn all(timeline: &TimelineDto) -> Vec<Uuid> {
    let clips = timeline.tracks.iter().flat_map(|track| &track.clips);
    clips.map(|clip| clip.id).collect()
}

fn nested(timeline: &TimelineDto) -> (Uuid, Uuid) {
    let found = clips(timeline, TrackType::Video)
        .into_iter()
        .find_map(|clip| match clip.kind {
            ClipKind::Nested { sequence, .. } => Some((clip.id, sequence)),
            _ => None,
        });
    found.unwrap()
}

#[tokio::test]
async fn clips_are_nested_edited_inside_and_put_back_with_undo() {
    let (setup, before) = montage().await;
    let nest = TimelineCommandDto::Nest {
        clips: all(&before),
    };
    let outer = edited(&setup, vec![nest]).await;
    let (holder, sequence) = nested(&outer);
    assert_eq!(all(&outer).len(), 2);
    assert_eq!(outer.duration_ticks, before.duration_ticks);
    let opened = outer.opened(sequence).unwrap();
    assert_eq!(all(&opened).len(), all(&before).len());

    let first = clips(&opened, TrackType::Video)[0].id;
    let color = ColorDto {
        exposure: 0.5,
        ..ColorDto::default()
    };
    let commands = vec![
        TimelineCommandDto::SetColor { clip: first, color },
        TimelineCommandDto::Split {
            clip: first,
            at_ticks: SECOND,
        },
    ];
    let inside = TimelineCommandDto::inside(Some(sequence), commands);
    let changed = edited(&setup, inside).await;
    assert_eq!(all(&changed), all(&outer));
    let opened = changed.opened(sequence).unwrap();
    assert_eq!(clips(&opened, TrackType::Video).len(), 3);

    let flat = edited(&setup, vec![TimelineCommandDto::Unnest { clip: holder }]).await;
    assert_eq!(flat.nested, []);
    let colored = clips(&flat, TrackType::Video);
    assert_eq!(colored.len(), 3);
    assert!((colored[1].color.exposure - 0.5).abs() < 1e-6);
    for expected in [&changed, &outer, &before] {
        let undone = setup.core.undo(setup.project).await.unwrap();
        assert_eq!(undone.tracks, expected.tracks);
        assert_eq!(undone.nested, expected.nested);
    }
}

#[tokio::test]
async fn a_nested_edit_survives_a_restart_and_its_clips_keep_their_tools() {
    let (setup, before) = montage().await;
    let nest = TimelineCommandDto::Nest {
        clips: all(&before),
    };
    let (_, sequence) = nested(&*edited(&setup, vec![nest]).await);
    let core = core_at(&setup.folder, Script::new(false, vec![]));
    let project = setup.project;
    let restored = core.snapshot(project).await.unwrap();
    let opened = restored.opened(sequence).unwrap();
    let first = clips(&opened, TrackType::Video)[0].id;
    core.follow_face(project, first).await.unwrap();
    let framed = core.mask_face(project, first).await.unwrap();
    let opened = framed.opened(sequence).unwrap();
    let clip = clips(&opened, TrackType::Video)[0];
    assert!(clip.mask.is_some() && clip.is_animated(LookProperty::X) || clip.look.x.abs() > 0.01);
    let content = core.copy(project, vec![first]).await.unwrap();
    let paste = TimelineCommandDto::PasteClips {
        content,
        at_ticks: 20 * SECOND,
        mode: PlaceMode::Overwrite,
    };
    let commands = TimelineCommandDto::inside(Some(sequence), vec![paste]);
    let pasted = core
        .apply(project, framed.revision, commands)
        .await
        .unwrap();
    assert!(pasted.opened(sequence).unwrap().duration_ticks > 20 * SECOND);
}

#[tokio::test]
async fn a_format_change_reframes_what_is_inside_as_if_it_was_not_nested() {
    let (setup, before) = montage().await;
    let first = clips(&before, TrackType::Video)[0].id;
    let look = LookDto {
        x: 0.4,
        ..LookDto::default()
    };
    let moved = edited(
        &setup,
        vec![TimelineCommandDto::SetLook { clip: first, look }],
    )
    .await;
    let format = TimelineCommandDto::SetFormat {
        format: FormatDto::Horizontal,
    };
    let plain = edited(&setup, vec![format.clone()]).await;
    setup.core.undo(setup.project).await.unwrap();
    let nest = TimelineCommandDto::Nest { clips: all(&moved) };
    let (_, sequence) = nested(&*edited(&setup, vec![nest]).await);
    for commands in [
        vec![format.clone()],
        TimelineCommandDto::inside(Some(sequence), vec![format]),
    ] {
        let changed = edited(&setup, commands).await;
        assert_eq!((changed.width, changed.height), (1920, 1080));
        let opened = changed.opened(sequence).unwrap();
        assert_eq!(
            clips(&opened, TrackType::Video)[0].look,
            clips(&plain, TrackType::Video)[0].look
        );
        setup.core.undo(setup.project).await.unwrap();
    }
}

#[tokio::test]
async fn an_open_nested_clip_is_played_and_changed_by_the_assistant() {
    let folder = TempDir::new().unwrap();
    let source = folder
        .path()
        .join("talk.mp4")
        .to_string_lossy()
        .into_owned();
    std::fs::write(&source, b"media").unwrap();
    let script = Script::new(
        false,
        vec![
            vec![clip("c1", 0, 2000), clip("c2", 10_000, 13_000), done()],
            vec![("remove_clip", json!({"ref": "c2"})), done()],
        ],
    );
    let player = Arc::new(FakePlayer::default());
    let core = core_with(&folder, script, Some(player.clone()), Arc::new(FakeMedia));
    let model = AiModelDto {
        connection: AiConnectionDto::Local,
        model: "script".into(),
    };
    let chosen = AiSettingsDto {
        drafts: Some(model.clone()),
        changes: Some(model),
        posts: None,
    };
    core.save_ai_settings(chosen).await.unwrap();
    let project = core.create("Demo".into()).await.unwrap().id;
    let job = core.import(project, vec![source]).await.unwrap();
    finish(&core, job).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    finish(&core, core.analyze(project, asset).await.unwrap()).await;
    finish(&core, core.generate_draft(project, brief()).await.unwrap()).await;
    let before = core.snapshot(project).await.unwrap();
    core.open(project).unwrap();
    let nest = TimelineCommandDto::Nest {
        clips: all(&before),
    };
    let outer = core
        .apply(project, before.revision, vec![nest])
        .await
        .unwrap();
    let (_, sequence) = nested(&outer);
    let last = || player.0.lock().unwrap().last().unwrap().2;
    assert_eq!(last(), 2);
    core.open_nested(project, sequence).unwrap();
    assert_eq!(last(), all(&before).len());
    assert!(core.open_nested(project, Uuid::now_v7()).is_err());

    let job = core
        .refine(project, "quita el segundo".into())
        .await
        .unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Succeeded { .. }
    ));
    let refined = core.snapshot(project).await.unwrap();
    assert_eq!(all(&refined), all(&outer));
    let opened = refined.opened(sequence).unwrap();
    assert_eq!(clips(&opened, TrackType::Video).len(), 1);
    assert!(last() < all(&before).len());
    core.undo(project).await.unwrap();
    core.undo(project).await.unwrap();
    assert_eq!(last(), all(&before).len());
    let title = TimelineCommandDto::PlaceTitle {
        text: "Fuera".into(),
        at_ticks: 0,
        duration_ticks: SECOND,
    };
    let revision = core.snapshot(project).await.unwrap().revision;
    core.apply(project, revision, vec![title]).await.unwrap();
    assert_eq!(last(), all(&before).len() + 1);
}

#[tokio::test]
async fn a_face_mask_inside_never_lands_on_the_copy_that_was_unnested() {
    let (setup, before) = montage().await;
    let nest = TimelineCommandDto::Nest {
        clips: all(&before),
    };
    let outer = edited(&setup, vec![nest]).await;
    let (holder, sequence) = nested(&outer);
    let content = setup.core.copy(setup.project, vec![holder]).await.unwrap();
    let paste = TimelineCommandDto::PasteClips {
        content,
        at_ticks: 20 * SECOND,
        mode: PlaceMode::Overwrite,
    };
    edited(&setup, vec![paste]).await;
    let both = edited(&setup, vec![TimelineCommandDto::Unnest { clip: holder }]).await;
    let opened = both.opened(sequence).unwrap();
    let first = clips(&opened, TrackType::Video)[0].id;
    let framed = setup.core.mask_face(setup.project, first).await.unwrap();
    assert_eq!(framed.tracks, both.tracks);
    assert_ne!(framed.nested, both.nested);
}

#[tokio::test]
async fn cameras_are_synchronized_and_switched_inside_a_nested_clip() {
    let setup = setup(Script::new(true, vec![])).await;
    let created = multicam(&setup, &["cam-0.mp4", "other-0.mp4"]).await;
    let nest = TimelineCommandDto::Nest {
        clips: all(&created),
    };
    let outer = edited(&setup, vec![nest]).await;
    let (holder, sequence) = nested(&outer);
    let inside = outer.opened(sequence).unwrap();
    let switch = angle(&inside, 2, 10 * SECOND);
    let commands = TimelineCommandDto::inside(Some(sequence), vec![switch]);
    let switched = edited(&setup, commands).await;
    assert_eq!(all(&switched), all(&outer));
    let inside = switched.opened(sequence).unwrap();
    assert_eq!(seen(&inside), [(0, 1), (10, 2)]);

    setup.core.open_nested(setup.project, sequence).unwrap();
    let longer = multicam(&setup, &["new-0.mp4", "extra-0.mp4"]).await;
    assert_eq!(all(&longer), all(&outer));
    let longer = longer.opened(sequence).unwrap();
    assert!(longer.duration_ticks > inside.duration_ticks);
    let at = inside.duration_ticks + SECOND;
    assert_eq!(longer.angles_at(at).len(), 2);

    setup.core.undo(setup.project).await.unwrap();
    let flat = edited(&setup, vec![TimelineCommandDto::Unnest { clip: holder }]).await;
    assert_eq!(seen(&flat), [(0, 1), (10, 2)]);
}

#[tokio::test]
async fn unnesting_tells_which_own_settings_of_the_clip_are_lost() {
    let (setup, before) = montage().await;
    let nest = TimelineCommandDto::Nest {
        clips: all(&before),
    };
    let plain = edited(&setup, vec![nest]).await;
    let (holder, _) = nested(&plain);
    assert_eq!(plain.lost_by_unnesting(holder), []);
    let sound = clips(&plain, TrackType::Audio)[0].id;
    let quiet = VolumeDto {
        gain_db: -6.0,
        ..VolumeDto::default()
    };
    let blend = TimelineCommandDto::SetBlend {
        clip: holder,
        blend: BlendDto::Screen,
    };
    let color = ColorDto {
        exposure: 0.5,
        ..ColorDto::default()
    };
    let own = vec![
        blend,
        TimelineCommandDto::SetColor {
            clip: holder,
            color,
        },
        TimelineCommandDto::SetVolume {
            clip: sound,
            volume: quiet,
        },
        TimelineCommandDto::SetSpeed {
            clip: holder,
            percent: 200.0,
        },
    ];
    let changed = edited(&setup, own).await;
    let lost = [
        AttributeGroup::Color,
        AttributeGroup::Sound,
        AttributeGroup::Speed,
        AttributeGroup::Effects,
    ];
    assert_eq!(changed.lost_by_unnesting(holder), lost);
    let inner = clips(&before, TrackType::Video)[0].id;
    assert_eq!(before.lost_by_unnesting(inner), []);
    let unnest = TimelineCommandDto::Unnest { clip: holder };
    let flat = edited(&setup, vec![unnest]).await;
    let shown = clips(&flat, TrackType::Video);
    assert!(shown.iter().all(|clip| clip.color == ColorDto::default()));
}

#[tokio::test]
async fn a_transition_that_passes_to_the_first_clip_is_not_lost() {
    let (setup, before) = montage().await;
    let last = clips(&before, TrackType::Video).last().unwrap().id;
    let nest = TimelineCommandDto::Nest { clips: vec![last] };
    let (holder, _) = nested(&*edited(&setup, vec![nest]).await);
    let transition = TimelineCommandDto::SetTransition {
        clip: holder,
        transition: Some(TransitionDto {
            style: TransitionStyle::Dissolve,
            duration_ticks: SECOND / 2,
            curve: contracts::Curve::Linear,
        }),
    };
    let changed = edited(&setup, vec![transition]).await;
    let kept = changed.lost_by_unnesting(holder).is_empty();
    let unnest = TimelineCommandDto::Unnest { clip: holder };
    let flat = edited(&setup, vec![unnest]).await;
    let start = clips(&changed, TrackType::Video)
        .iter()
        .find(|clip| clip.id == holder)
        .unwrap()
        .start_ticks;
    let first = clips(&flat, TrackType::Video)
        .into_iter()
        .find(|clip| clip.start_ticks == start)
        .unwrap();
    assert!(kept && first.transition.is_some());
}
