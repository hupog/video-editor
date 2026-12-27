use crate::mapping::{edit, internal, invalid};
use contracts::{
    BlendDto, Curve, EffectChangeDto, EffectDto, EffectKindDto, EffectParameterDto,
    EffectPresetDto, EffectValueDto, LookProperty, Result, TransitionStyle,
};
use domain::{
    Animated, BlendMode, Clip, Easing, EditCommand, EditError, Effect, EffectId, EffectKind,
    EffectParameter, EffectPreset, Handles, TimeCode, Transform, TransitionKind,
};
use uuid::Uuid;

const KINDS: [(EffectKind, EffectKindDto); 21] = [
    (EffectKind::BackgroundFill, EffectKindDto::BackgroundFill),
    (EffectKind::GaussianBlur, EffectKindDto::GaussianBlur),
    (EffectKind::DirectionalBlur, EffectKindDto::DirectionalBlur),
    (EffectKind::ZoomBlur, EffectKindDto::ZoomBlur),
    (EffectKind::Sharpen, EffectKindDto::Sharpen),
    (EffectKind::Glow, EffectKindDto::Glow),
    (EffectKind::Vignette, EffectKindDto::Vignette),
    (EffectKind::Grain, EffectKindDto::Grain),
    (
        EffectKind::ChromaticAberration,
        EffectKindDto::ChromaticAberration,
    ),
    (EffectKind::Glitch, EffectKindDto::Glitch),
    (EffectKind::Mirror, EffectKindDto::Mirror),
    (EffectKind::Tile, EffectKindDto::Tile),
    (EffectKind::Crop, EffectKindDto::Crop),
    (EffectKind::RoundedCorners, EffectKindDto::RoundedCorners),
    (EffectKind::Border, EffectKindDto::Border),
    (EffectKind::DropShadow, EffectKindDto::DropShadow),
    (EffectKind::Shake, EffectKindDto::Shake),
    (EffectKind::LightLeak, EffectKindDto::LightLeak),
    (EffectKind::Flash, EffectKindDto::Flash),
    (EffectKind::Duotone, EffectKindDto::Duotone),
    (EffectKind::Outline, EffectKindDto::Outline),
];

const PARAMETERS: [(EffectParameter, EffectParameterDto); 17] = [
    (EffectParameter::Amount, EffectParameterDto::Amount),
    (EffectParameter::Size, EffectParameterDto::Size),
    (EffectParameter::Softness, EffectParameterDto::Softness),
    (EffectParameter::Threshold, EffectParameterDto::Threshold),
    (EffectParameter::Opacity, EffectParameterDto::Opacity),
    (EffectParameter::Shade, EffectParameterDto::Shade),
    (EffectParameter::Angle, EffectParameterDto::Angle),
    (EffectParameter::Distance, EffectParameterDto::Distance),
    (EffectParameter::Speed, EffectParameterDto::Speed),
    (EffectParameter::Count, EffectParameterDto::Count),
    (EffectParameter::Position, EffectParameterDto::Position),
    (EffectParameter::X, EffectParameterDto::X),
    (EffectParameter::Y, EffectParameterDto::Y),
    (EffectParameter::Left, EffectParameterDto::Left),
    (EffectParameter::Right, EffectParameterDto::Right),
    (EffectParameter::Top, EffectParameterDto::Top),
    (EffectParameter::Bottom, EffectParameterDto::Bottom),
];

const BLENDS: [(BlendMode, BlendDto); 9] = [
    (BlendMode::Normal, BlendDto::Normal),
    (BlendMode::Multiply, BlendDto::Multiply),
    (BlendMode::Screen, BlendDto::Screen),
    (BlendMode::Overlay, BlendDto::Overlay),
    (BlendMode::SoftLight, BlendDto::SoftLight),
    (BlendMode::Add, BlendDto::Add),
    (BlendMode::Darken, BlendDto::Darken),
    (BlendMode::Lighten, BlendDto::Lighten),
    (BlendMode::Difference, BlendDto::Difference),
];

const TRANSITIONS: [(TransitionKind, TransitionStyle); 22] = [
    (TransitionKind::Dissolve, TransitionStyle::Dissolve),
    (
        TransitionKind::FadeThroughBlack,
        TransitionStyle::FadeThroughBlack,
    ),
    (TransitionKind::SlideLeft, TransitionStyle::SlideLeft),
    (TransitionKind::SlideRight, TransitionStyle::SlideRight),
    (TransitionKind::SlideUp, TransitionStyle::SlideUp),
    (TransitionKind::SlideDown, TransitionStyle::SlideDown),
    (TransitionKind::CoverLeft, TransitionStyle::CoverLeft),
    (TransitionKind::CoverRight, TransitionStyle::CoverRight),
    (TransitionKind::CoverUp, TransitionStyle::CoverUp),
    (TransitionKind::CoverDown, TransitionStyle::CoverDown),
    (TransitionKind::WipeLeft, TransitionStyle::WipeLeft),
    (TransitionKind::WipeRight, TransitionStyle::WipeRight),
    (TransitionKind::WipeUp, TransitionStyle::WipeUp),
    (TransitionKind::WipeDown, TransitionStyle::WipeDown),
    (TransitionKind::Iris, TransitionStyle::Iris),
    (TransitionKind::Zoom, TransitionStyle::Zoom),
    (TransitionKind::Spin, TransitionStyle::Spin),
    (TransitionKind::WhipPan, TransitionStyle::WhipPan),
    (TransitionKind::Glitch, TransitionStyle::Glitch),
    (TransitionKind::FlashWhite, TransitionStyle::FlashWhite),
    (TransitionKind::DissolveBlur, TransitionStyle::DissolveBlur),
    (
        TransitionKind::DissolveLight,
        TransitionStyle::DissolveLight,
    ),
];

fn shown<A: Copy + PartialEq, B: Copy>(table: &[(A, B)], wanted: A) -> B {
    let found = table.iter().find(|(known, _)| *known == wanted);
    found.unwrap_or(&table[0]).1
}

fn asked<A: Copy, B: Copy + PartialEq>(table: &[(A, B)], wanted: B) -> A {
    let found = table.iter().find(|(_, known)| *known == wanted);
    found.unwrap_or(&table[0]).0
}

pub(crate) fn transition_style(kind: TransitionKind) -> TransitionStyle {
    shown(&TRANSITIONS, kind)
}

pub(crate) fn transition_kind(style: TransitionStyle) -> TransitionKind {
    asked(&TRANSITIONS, style)
}

pub(crate) fn blend(mode: BlendMode) -> BlendDto {
    shown(&BLENDS, mode)
}

pub(crate) const fn curve(easing: Easing) -> Curve {
    match easing {
        Easing::Linear => Curve::Linear,
        Easing::Smooth => Curve::Smooth,
        Easing::Hold => Curve::Hold,
        Easing::EaseIn => Curve::EaseIn,
        Easing::EaseOut => Curve::EaseOut,
        Easing::Custom(Handles { x1, y1, x2, y2 }) => Curve::Custom([x1, y1, x2, y2]),
    }
}

pub(crate) const fn easing(curve: Curve) -> Easing {
    match curve {
        Curve::Linear => Easing::Linear,
        Curve::Smooth => Easing::Smooth,
        Curve::Hold => Easing::Hold,
        Curve::EaseIn => Easing::EaseIn,
        Curve::EaseOut => Easing::EaseOut,
        Curve::Custom([x1, y1, x2, y2]) => Easing::Custom(Handles { x1, y1, x2, y2 }),
    }
}

pub(crate) fn effects(clip: &Clip) -> Vec<EffectDto> {
    let value = |effect: &Effect| {
        let settings = effect.kind.settings().iter();
        settings
            .map(|setting| EffectValueDto {
                parameter: shown(&PARAMETERS, setting.parameter),
                value: effect.sample(setting.parameter, TimeCode::ZERO),
                least: setting.least,
                most: setting.most,
            })
            .collect()
    };
    let colors = |effect: &Effect| {
        let known = effect.kind.usual_colors().iter().enumerate();
        known.map(|(index, _)| effect.color(index)).collect()
    };
    clip.effects
        .iter()
        .map(|effect| EffectDto {
            id: *effect.id.as_uuid(),
            kind: shown(&KINDS, effect.kind),
            enabled: effect.enabled,
            values: value(effect),
            colors: colors(effect),
        })
        .collect()
}

pub(crate) fn animated_values(clip: &Clip) -> impl Iterator<Item = (LookProperty, &Animated)> {
    clip.effects.iter().flat_map(|effect| {
        let id = *effect.id.as_uuid();
        effect.values.iter().map(move |(parameter, value)| {
            let property = LookProperty::Effect(id, shown(&PARAMETERS, *parameter));
            (property, value)
        })
    })
}

pub(crate) fn blended(clip: Uuid, mode: BlendDto) -> EditCommand {
    EditCommand::SetBlend {
        clip: domain::ClipId::from_uuid(clip),
        blend: asked(&BLENDS, mode),
    }
}

fn position(effects: &[Effect], id: Uuid) -> Result<usize> {
    let id = EffectId::from_uuid(id);
    let found = effects.iter().position(|effect| effect.id == id);
    found.ok_or_else(|| invalid("the clip does not have this effect"))
}

fn with_value(
    effect: &mut Effect,
    parameter: EffectParameter,
    change: impl FnOnce(&Animated) -> Animated,
) -> Result<()> {
    let setting = effect
        .kind
        .settings()
        .iter()
        .find(|setting| setting.parameter == parameter)
        .ok_or_else(|| edit(&EditError::NotApplicable))?;
    let changed = change(&effect.value(setting));
    effect.values.insert(parameter, changed);
    Ok(())
}

fn fills(effects: &[Effect]) -> bool {
    effects
        .iter()
        .any(|effect| effect.kind == EffectKind::BackgroundFill)
}

pub(crate) fn stacked(clip: &Clip, effects: Vec<Effect>) -> Vec<EditCommand> {
    let centered = Transform {
        fit: clip.transform.fit,
        rotation: clip.transform.rotation.clone(),
        opacity: clip.transform.opacity.clone(),
        ..Transform::default()
    };
    let is_new = fills(&effects) && !fills(&clip.effects) && clip.transform != centered;
    let mut commands = vec![command(clip, effects)];
    commands.extend(is_new.then_some(EditCommand::SetTransform {
        clip: clip.id,
        transform: centered,
    }));
    commands
}

fn command(clip: &Clip, effects: Vec<Effect>) -> EditCommand {
    EditCommand::SetEffects {
        clip: clip.id,
        effects,
    }
}

pub(crate) fn changed(clip: &Clip, change: EffectChangeDto) -> Result<Vec<EditCommand>> {
    let mut effects = clip.effects.clone();
    match change {
        EffectChangeDto::Add { kind } => effects.push(Effect::new(asked(&KINDS, kind))),
        EffectChangeDto::Remove { effect } => {
            effects.remove(position(&effects, effect)?);
        }
        EffectChangeDto::Place {
            effect,
            position: to,
        } => {
            let moved = effects.remove(position(&effects, effect)?);
            effects.insert(to.min(effects.len()), moved);
        }
        EffectChangeDto::Enable { effect, enabled } => {
            let index = position(&effects, effect)?;
            effects[index].enabled = enabled;
        }
        EffectChangeDto::SetValue {
            effect,
            parameter,
            value,
        } => {
            let index = position(&effects, effect)?;
            let parameter = asked(&PARAMETERS, parameter);
            with_value(&mut effects[index], parameter, |_| Animated::Fixed(value))?;
        }
        EffectChangeDto::SetColor {
            effect,
            index: slot,
            color,
        } => {
            let index = position(&effects, effect)?;
            let effect = &mut effects[index];
            let known = effect.kind.usual_colors().len();
            let mut colors: Vec<_> = (0..known).map(|index| effect.color(index)).collect();
            *colors
                .get_mut(slot)
                .ok_or_else(|| edit(&EditError::NotApplicable))? = color;
            effect.colors = colors;
        }
        EffectChangeDto::Use { content } => {
            let saved: Vec<Effect> = serde_json::from_str(&content)
                .map_err(|_| invalid("the saved effects are not valid"))?;
            effects = renewed(saved);
        }
        EffectChangeDto::Clear => effects.clear(),
    }
    Ok(stacked(clip, effects))
}

pub(crate) fn renewed(effects: Vec<Effect>) -> Vec<Effect> {
    let fresh = |effect| Effect {
        id: EffectId::generate(),
        ..effect
    };
    effects.into_iter().map(fresh).collect()
}

pub(crate) fn animated(
    clip: &Clip,
    effect: Uuid,
    parameter: EffectParameterDto,
    change: impl FnOnce(&Animated) -> Animated,
) -> Result<EditCommand> {
    let mut effects = clip.effects.clone();
    let index = position(&effects, effect)?;
    with_value(&mut effects[index], asked(&PARAMETERS, parameter), change)?;
    Ok(command(clip, effects))
}

pub(crate) fn preset(saved: &EffectPreset) -> Result<EffectPresetDto> {
    let kinds = saved.effects.iter();
    Ok(EffectPresetDto {
        name: saved.name.clone(),
        kinds: kinds.map(|effect| shown(&KINDS, effect.kind)).collect(),
        content: serde_json::to_string(&saved.effects).map_err(|error| internal(&error))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_goes_to_the_domain_and_comes_back() {
        for style in TransitionStyle::ALL {
            assert_eq!(transition_style(transition_kind(style)), style);
        }
        for kind in EffectKindDto::ALL {
            assert_eq!(shown(&KINDS, asked(&KINDS, kind)), kind);
        }
        for parameter in EffectParameterDto::ALL {
            assert_eq!(shown(&PARAMETERS, asked(&PARAMETERS, parameter)), parameter);
        }
        for mode in BlendDto::ALL {
            assert_eq!(blend(asked(&BLENDS, mode)), mode);
        }
    }

    #[test]
    fn the_curve_on_screen_is_the_curve_of_the_video() {
        let curves = [
            Curve::Linear,
            Curve::Smooth,
            Curve::Hold,
            Curve::EaseIn,
            Curve::EaseOut,
            Curve::Custom([10, -50, 80, 150]),
        ];
        for shape in curves {
            assert_eq!(curve(easing(shape)), shape);
            for step in [0.0, 0.2, 0.5, 0.9] {
                assert!((easing(shape).ease(step) - shape.ease(step)).abs() < 1e-5);
            }
        }
    }
}
