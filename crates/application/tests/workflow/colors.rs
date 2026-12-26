use super::*;
use contracts::{
    CameraLogDto, ColorChangeDto, ColorDto, ColorService, ColorSourceDto, ColorStepDto, CompareDto,
    MaskDto, MaskShapeDto, ToneDto,
};
use domain::{Compared, Content};

const SECOND: i64 = contracts::TICKS_PER_SECOND;

pub(super) fn painted(timeline: &Timeline, at: TimeCode) -> Thumbnail {
    let seen = timeline.tracks().iter().rev();
    let clip = seen
        .filter(|track| !track.state.hidden)
        .find_map(|track| track.clip_at(at));
    let is_cold = clip.is_some_and(
        |clip| matches!(&clip.content, Content::Title { title } if title.text == "Frío"),
    );
    let pixels = (0..=255_u8).flat_map(|level| {
        if is_cold {
            [level / 3 + 20, level / 2 + 40, level / 2 + 120, 255]
        } else {
            [level / 2 + 60, level / 3 + 20, level / 4, 255]
        }
    });
    Thumbnail {
        width: 16,
        height: 16,
        rgba: pixels.collect(),
    }
}

async fn applied(setup: &Setup, commands: Vec<TimelineCommandDto>) -> Arc<TimelineDto> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let result = setup.core.apply(setup.project, revision, commands);
    result.await.unwrap()
}

fn graded(timeline: &TimelineDto, clip: Uuid) -> &ClipDto {
    let mut clips = timeline.tracks.iter().flat_map(|track| &track.clips);
    clips.find(|own| own.id == clip).unwrap()
}

async fn two_titles() -> (Setup, [Uuid; 2]) {
    let setup = setup(Script::new(true, vec![])).await;
    let title = |text: &str, at_ticks| TimelineCommandDto::PlaceTitle {
        text: text.into(),
        at_ticks,
        duration_ticks: 4 * SECOND,
    };
    let shown = applied(&setup, vec![title("Cálido", 0), title("Frío", 5 * SECOND)]).await;
    let ids: Vec<_> = clips(&shown, TrackType::Video)
        .iter()
        .map(|clip| clip.id)
        .collect();
    (setup, [ids[0], ids[1]])
}

fn change(clips: &[Uuid], change: ColorChangeDto) -> Vec<TimelineCommandDto> {
    vec![TimelineCommandDto::ChangeColor {
        clips: clips.to_vec(),
        change,
    }]
}

#[tokio::test]
async fn steps_reach_several_clips_in_one_step_that_is_undone() {
    let (setup, ids) = two_titles().await;
    let step = ColorStepDto {
        exposure: 0.4,
        tone: Some(ToneDto::SKY),
        mask: Some(MaskDto::new(MaskShapeDto::Ellipse)),
        ..ColorStepDto::default()
    };
    let steps = vec![step.clone(), ColorStepDto::default()];
    let shown = applied(&setup, change(&ids, ColorChangeDto::Steps { steps })).await;
    for id in ids {
        assert_eq!(graded(&shown, id).color_steps[0], step);
    }
    let camera = CameraLogDto::SLog3;
    let shown = applied(
        &setup,
        change(&ids[..1], ColorChangeDto::SetCamera { camera }),
    )
    .await;
    assert_eq!(graded(&shown, ids[0]).camera, camera);
    setup.core.undo(setup.project).await.unwrap();
    let back = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(graded(&back, ids[1]).color_steps, []);
    let steps = vec![ColorStepDto::default(); 9];
    let revision = back.revision;
    let commands = change(&ids, ColorChangeDto::Steps { steps });
    let refused = setup.core.apply(setup.project, revision, commands).await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
}

#[tokio::test]
async fn a_saved_look_is_put_on_other_clips_as_strong_as_asked() {
    let (setup, ids) = two_titles().await;
    let core = &setup.core;
    let save = |name: &str| core.save_color_look(setup.project, ids[0], name.into());
    assert!(save("Mío").await.is_err());
    let color = ColorDto {
        exposure: 1.0,
        ..ColorDto::default()
    };
    let steps = vec![ColorStepDto {
        saturation: 0.5,
        ..ColorStepDto::default()
    }];
    let mut commands = change(&ids[..1], ColorChangeDto::Steps { steps });
    commands.push(TimelineCommandDto::SetColor {
        clip: ids[0],
        color,
    });
    applied(&setup, commands).await;
    save("Mío").await.unwrap();
    save("mío").await.unwrap();
    assert!(save("Faded film").await.is_err());
    let looks = core.color_looks().await.unwrap();
    let own: Vec<_> = looks.iter().filter(|look| look.is_own()).collect();
    assert_eq!(own.len(), 1);
    let content = own[0].content.clone();
    let strength = 0.5;
    let used = ColorChangeDto::UseLook { content, strength };
    let shown = applied(&setup, change(&ids[1..], used)).await;
    let clip = graded(&shown, ids[1]);
    assert!((clip.color.exposure - 0.5).abs() < 1e-6);
    assert!((clip.color_steps[0].strength - 0.5).abs() < 1e-6);
    assert_eq!(clip.color_steps[0].look, "mío");
    core.forget_color_look("MÍO".into()).await.unwrap();
    assert!(core.forget_color_look("Mío".into()).await.is_err());
}

#[tokio::test]
async fn balance_and_match_leave_values_that_can_be_changed() {
    let (setup, [warm, cold]) = two_titles().await;
    let (core, project) = (&setup.core, setup.project);
    for _ in 0..2 {
        let shown = core.balance_color(project, warm, SECOND).await.unwrap();
        let steps = &graded(&shown, warm).color_steps;
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].name, ColorStepDto::BALANCE);
        assert!(steps[0].temperature < -0.05, "{steps:?}");
    }
    let source = ColorSourceDto::Clip(cold);
    let matched = core.match_color(project, vec![warm], source.clone());
    let steps = graded(&matched.await.unwrap(), warm).color_steps.clone();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[1].name, ColorStepDto::MATCH);
    let blue = &steps[1].curves.blue;
    assert!(blue.iter().all(|[from, to]| to > from), "{blue:?}");
    let itself = core.match_color(project, vec![warm, cold], source).await;
    assert!(itself.is_err());
    let back = core.undo(project).await.unwrap();
    assert_eq!(graded(&back, warm).color_steps.len(), 1);
}

#[tokio::test]
async fn a_still_is_kept_to_compare_and_to_match() {
    let first = two_titles().await;
    let (setup, [warm, _]) = &first;
    let player = Arc::new(FakePlayer::default());
    let core = core_with(
        &setup.folder,
        Script::new(false, vec![]),
        Some(player.clone()),
        Arc::new(FakeMedia),
    );
    let project = setup.project;
    let save = |name: &str, at| core.save_still(project, name.into(), at);
    assert!(save("Tarde", 100 * SECOND).await.is_err());
    save("Frío", 6 * SECOND).await.unwrap();
    save("frío", 7 * SECOND).await.unwrap();
    let stills = core.stills(project).await.unwrap();
    assert_eq!(stills.len(), 1);
    assert_eq!(stills[0].at_ticks, 7 * SECOND);
    let with = |still: Option<&str>| CompareDto {
        still: still.map(Into::into),
        split: 0.4,
    };
    let compared = || player.2.lock().unwrap().clone().map(|own| own.with);
    core.compare_color(project, Some(with(None))).await.unwrap();
    assert_eq!(compared(), Some(Compared::WithoutColor));
    core.compare_color(project, Some(with(Some("FRÍO"))))
        .await
        .unwrap();
    assert!(matches!(compared(), Some(Compared::Still(still, _)) if still.name == "frío"));
    let unknown = core.compare_color(project, Some(with(Some("Otra")))).await;
    assert!(unknown.is_err());
    core.compare_color(project, None).await.unwrap();
    assert_eq!(compared(), None);
    let source = ColorSourceDto::Still("frío".into());
    let shown = core
        .match_color(project, vec![*warm], source)
        .await
        .unwrap();
    assert_ne!(
        graded(&shown, *warm).color_steps[0].curves.blue,
        Vec::<[f32; 2]>::new()
    );
    core.forget_still(project, "Frío".into()).await.unwrap();
    assert_eq!(core.stills(project).await.unwrap(), []);
}

#[tokio::test]
async fn the_eyedropper_and_nested_clips_work_together() {
    let (setup, [warm, cold]) = two_titles().await;
    let (core, project) = (&setup.core, setup.project);
    let nest = TimelineCommandDto::Nest {
        clips: vec![warm, cold],
    };
    let sequence = applied(&setup, vec![nest]).await.nested[0].id;
    let step = ColorStepDto::default();
    let id = step.id;
    let steps = vec![step];
    let commands = change(&[cold], ColorChangeDto::Steps { steps });
    let inside = TimelineCommandDto::InNested { sequence, commands };
    applied(&setup, vec![inside]).await;
    let picked = core.tone_at(project, cold, id, 6 * SECOND, [0.5, 0.5]);
    let tone = picked.await.unwrap();
    assert!((200.0..240.0).contains(&tone.hue), "{tone:?}");
    let shown = core.balance_color(project, cold, 6 * SECOND).await.unwrap();
    let opened = shown.opened(sequence).unwrap();
    assert_eq!(graded(&opened, cold).color_steps.len(), 2);
}

#[tokio::test]
async fn the_assistant_uses_looks_steps_balance_and_match_in_one_step() {
    let color = |name: &str, color: &str| {
        let input = json!({"refs": [name], "color": color});
        ("adjust_clips", input)
    };
    let steps = r#"[{"name": "sky", "saturation": 1.3, "tone": {"hue": 210, "width": 70}}]"#;
    let turns = vec![
        vec![clip("c1", 0, 2000), clip("c2", 3000, 5000), done()],
        vec![color("c1", "help")],
        vec![
            color("c1", steps),
            color("c1", "Teal and orange 50"),
            color("c1", "auto"),
            color("c2", "match c1"),
            color("c2", "camera v_log"),
            done(),
        ],
    ];
    let script = Script::new(false, turns);
    let setup = setup(script.clone()).await;
    let (core, project) = (&setup.core, setup.project);
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(core, job).await;
    let job = core.refine(project, "Color de cine".into()).await.unwrap();
    let state = finish(core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let shown = core.snapshot(project).await.unwrap();
    let pictures = clips(&shown, TrackType::Video);
    let names: Vec<_> = pictures[0]
        .color_steps
        .iter()
        .map(|step| (&*step.name, step.look.is_empty()))
        .collect();
    assert_eq!(
        names,
        [("balance", true), ("sky", true), ("", false), ("", false)]
    );
    assert_eq!(pictures[1].color_steps[0].name, ColorStepDto::MATCH);
    assert_eq!(pictures[1].camera, CameraLogDto::VLog);
    let seen = format!("{:?}", script.seen.lock().unwrap().last().unwrap().messages);
    assert!(seen.contains("Faded film") && seen.contains("hue_saturation"));
    let back = core.undo(project).await.unwrap();
    assert_eq!(clips(&back, TrackType::Video)[0].color_steps, []);
}
