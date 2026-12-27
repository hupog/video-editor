use super::*;
use contracts::{
    BlendDto, EffectChangeDto, EffectDto, EffectKindDto, EffectParameterDto, EffectPresetService,
    MoveDto, TransitionDto, TransitionStyle,
};

const SECOND: i64 = contracts::TICKS_PER_SECOND;

async fn applied(setup: &Setup, command: TimelineCommandDto) -> Arc<TimelineDto> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let result = setup.core.apply(setup.project, revision, vec![command]);
    result.await.unwrap()
}

fn picture(timeline: &TimelineDto) -> &ClipDto {
    clips(timeline, TrackType::Video)[0]
}

fn kinds(clip: &ClipDto) -> Vec<EffectKindDto> {
    clip.effects.iter().map(|effect| effect.kind).collect()
}

fn amount(effect: &EffectDto) -> f32 {
    effect.value(EffectParameterDto::Amount).unwrap().value
}

async fn titled() -> (Setup, Uuid) {
    let setup = setup(Script::new(true, vec![])).await;
    let title = TimelineCommandDto::PlaceTitle {
        text: "Hola".into(),
        at_ticks: 0,
        duration_ticks: 4 * SECOND,
    };
    let clip = picture(&*applied(&setup, title).await).id;
    (setup, clip)
}

async fn changed(setup: &Setup, clip: Uuid, change: EffectChangeDto) -> Arc<TimelineDto> {
    applied(setup, TimelineCommandDto::ChangeEffects { clip, change }).await
}

#[tokio::test]
async fn a_stack_is_built_reordered_animated_and_undone_step_by_step() {
    let (setup, clip) = titled().await;
    for kind in [EffectKindDto::GaussianBlur, EffectKindDto::Border] {
        changed(&setup, clip, EffectChangeDto::Add { kind }).await;
    }
    let shown = setup.core.snapshot(setup.project).await.unwrap();
    let (blur, border) = (picture(&shown).effects[0].id, picture(&shown).effects[1].id);
    let place = EffectChangeDto::Place {
        effect: border,
        position: 0,
    };
    let shown = changed(&setup, clip, place).await;
    assert_eq!(
        kinds(picture(&shown)),
        [EffectKindDto::Border, EffectKindDto::GaussianBlur]
    );
    let color = EffectChangeDto::SetColor {
        effect: border,
        index: 0,
        color: [1, 2, 3],
    };
    let shown = changed(&setup, clip, color).await;
    assert_eq!(picture(&shown).effects[0].colors, [[1, 2, 3]]);
    let off = EffectChangeDto::Enable {
        effect: border,
        enabled: false,
    };
    assert!(!picture(&*changed(&setup, clip, off).await).effects[0].enabled);

    let property = LookProperty::Effect(blur, EffectParameterDto::Amount);
    let keyframe = |at_ticks, value| TimelineCommandDto::SetKeyframe {
        clip,
        keyframe: KeyframeDto {
            property,
            at_ticks,
            value,
            curve: Curve::EaseIn,
        },
    };
    applied(&setup, keyframe(0, 0.0)).await;
    let shown = applied(&setup, keyframe(2 * SECOND, 80.0)).await;
    let moving = picture(&shown).value_at(property, SECOND);
    assert!(moving > 10.0 && moving < 40.0, "{moving}");
    let back = setup.core.undo(setup.project).await.unwrap();
    assert!(picture(&back).value_at(property, SECOND).abs() < 1e-4);

    let removed = changed(&setup, clip, EffectChangeDto::Remove { effect: blur }).await;
    assert_eq!(kinds(picture(&removed)), [EffectKindDto::Border]);
}

#[tokio::test]
async fn a_filled_background_centers_the_clip_in_the_same_step() {
    let (setup, clip) = titled().await;
    let look = LookDto {
        x: 0.4,
        scale: 1.5,
        opacity: 0.8,
        ..LookDto::default()
    };
    applied(&setup, TimelineCommandDto::SetLook { clip, look }).await;
    let kind = EffectKindDto::BackgroundFill;
    let shown = changed(&setup, clip, EffectChangeDto::Add { kind }).await;
    let expected = LookDto {
        opacity: 0.8,
        ..LookDto::default()
    };
    assert_eq!(picture(&shown).look, expected);
    let back = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(picture(&back).look, look);
    assert_eq!(kinds(picture(&back)), []);
}

#[tokio::test]
async fn saved_effects_are_used_by_name_on_other_clips_and_after_a_restart() {
    let (setup, clip) = titled().await;
    let kind = EffectKindDto::Glow;
    changed(&setup, clip, EffectChangeDto::Add { kind }).await;
    let core = &setup.core;
    for name in [" ".into(), "a".repeat(61)] {
        let refused = core.save_effect_preset(setup.project, clip, name).await;
        assert!(
            refused
                .unwrap_err()
                .to_string()
                .contains("empty or too long")
        );
    }
    for _ in 0..2 {
        core.save_effect_preset(setup.project, clip, "Sueño".into())
            .await
            .unwrap();
    }
    let cleared = changed(&setup, clip, EffectChangeDto::Clear).await;
    assert_eq!(kinds(picture(&cleared)), []);
    let saved = core.effect_presets().await.unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].kinds, [kind]);
    let content = saved[0].content.clone();
    let shown = changed(&setup, clip, EffectChangeDto::Use { content }).await;
    assert!((amount(&picture(&shown).effects[0]) - 50.0).abs() < 1e-4);
    core.forget_effect_preset("sueño".into()).await.unwrap();
    assert_eq!(core.effect_presets().await.unwrap(), []);
}

#[tokio::test]
async fn looks_of_nested_clips_change_like_the_others() {
    let (setup, clip) = titled().await;
    let clips = vec![clip];
    let outer = applied(&setup, TimelineCommandDto::Nest { clips }).await;
    let sequence = outer.nested[0].id;
    let kind = EffectKindDto::Shake;
    let commands = vec![
        TimelineCommandDto::ChangeEffects {
            clip,
            change: EffectChangeDto::Add { kind },
        },
        TimelineCommandDto::SetBlend {
            clip,
            blend: BlendDto::Screen,
        },
        TimelineCommandDto::ApplyMove {
            clip,
            style: MoveDto::ZoomIn,
            at_ticks: 0,
        },
        TimelineCommandDto::SetTransition {
            clip,
            transition: Some(TransitionDto {
                style: TransitionStyle::Iris,
                duration_ticks: SECOND,
                curve: Curve::Custom([10, 0, 90, 100]),
            }),
        },
    ];
    let inside = TimelineCommandDto::InNested { sequence, commands };
    let changed = applied(&setup, inside).await;
    let opened = changed.opened(sequence).unwrap();
    let inner = picture(&opened);
    assert_eq!(kinds(inner), [kind]);
    assert_eq!(inner.blend, BlendDto::Screen);
    assert!((inner.value_at(LookProperty::Scale, 4 * SECOND) - 1.15).abs() < 1e-4);
    let transition = inner.transition.unwrap();
    assert_eq!(transition.curve, Curve::Custom([10, 0, 90, 100]));
    let back = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(kinds(picture(&back.opened(sequence).unwrap())), []);
}
