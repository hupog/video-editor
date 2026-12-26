use super::options::AdjustClips;
use super::{Drafting, TRANSITION, spec};
use crate::effects::{renewed, stacked};
use crate::moves;
use contracts::MoveDto;
use domain::{
    Animated, BlendMode, Clip, Easing, EditCommand, Effect, EffectKind, EffectParameter,
    EffectPreset, Keyframe, TimeCode, ToolSpec, Transition, TransitionKind,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::fmt::Write;

const KINDS: [EffectKind; 21] = [
    EffectKind::BackgroundFill,
    EffectKind::GaussianBlur,
    EffectKind::DirectionalBlur,
    EffectKind::ZoomBlur,
    EffectKind::Sharpen,
    EffectKind::Glow,
    EffectKind::Vignette,
    EffectKind::Grain,
    EffectKind::ChromaticAberration,
    EffectKind::Glitch,
    EffectKind::Mirror,
    EffectKind::Tile,
    EffectKind::Crop,
    EffectKind::RoundedCorners,
    EffectKind::Border,
    EffectKind::DropShadow,
    EffectKind::Shake,
    EffectKind::LightLeak,
    EffectKind::Flash,
    EffectKind::Duotone,
    EffectKind::Outline,
];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Pace {
    #[default]
    Linear,
    Smooth,
    Hold,
    EaseIn,
    EaseOut,
}

impl Pace {
    pub(super) const fn easing(self) -> Easing {
        match self {
            Self::Linear => Easing::Linear,
            Self::Smooth => Easing::Smooth,
            Self::Hold => Easing::Hold,
            Self::EaseIn => Easing::EaseIn,
            Self::EaseOut => Easing::EaseOut,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EffectValue {
    #[schemars(with = "String")]
    name: EffectParameter,
    value: f32,
    #[schemars(description = "Only to animate it: time from the start of the clip.")]
    #[serde(default)]
    at_ms: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetEffect {
    r#ref: String,
    effect: EffectKind,
    #[serde(default)]
    values: Vec<EffectValue>,
    #[serde(default)]
    curve: Pace,
    #[schemars(description = "As #RRGGBB.")]
    #[serde(default)]
    colors: Vec<String>,
    #[schemars(description = "0 is applied first.")]
    #[serde(default)]
    position: Option<usize>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    remove: bool,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Movement {
    ZoomIn,
    ZoomOut,
    PunchIn,
    Shake,
    EnterLeft,
    EnterRight,
    EnterTop,
    EnterBottom,
    LeaveLeft,
    LeaveRight,
    LeaveTop,
    LeaveBottom,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ClipTransition {
    None,
    Dissolve,
    ThroughBlack,
    #[schemars(description = "Pushes the previous clip out to the left.")]
    Slide,
    #[serde(untagged)]
    Other(TransitionKind),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetTransition {
    r#ref: String,
    #[schemars(
        with = "TransitionStyles",
        description = "slide_* pushes the previous clip away and cover_* comes in over it."
    )]
    style: ClipTransition,
    #[schemars(description = "From 100 to 3000. 500 is usual.")]
    #[serde(default)]
    duration_ms: Option<i64>,
    #[serde(default)]
    curve: Pace,
}

macro_rules! transition_styles {
    ($($name:ident),+ $(,)?) => {
        #[derive(JsonSchema)]
        #[schemars(rename_all = "snake_case")]
        #[expect(dead_code, reason = "it only describes the accepted names")]
        enum TransitionStyles {
            None,
            ThroughBlack,
            $($name),+
        }
    };
}

transition_styles!(
    Dissolve,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    CoverLeft,
    CoverRight,
    CoverUp,
    CoverDown,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    Iris,
    Zoom,
    Spin,
    WhipPan,
    Glitch,
    FlashWhite,
    DissolveBlur,
    DissolveLight,
);

const fn movement(asked: Movement) -> MoveDto {
    match asked {
        Movement::ZoomIn => MoveDto::ZoomIn,
        Movement::ZoomOut => MoveDto::ZoomOut,
        Movement::PunchIn => MoveDto::PunchIn,
        Movement::Shake => MoveDto::Shake,
        Movement::EnterLeft => MoveDto::EnterLeft,
        Movement::EnterRight => MoveDto::EnterRight,
        Movement::EnterTop => MoveDto::EnterTop,
        Movement::EnterBottom => MoveDto::EnterBottom,
        Movement::LeaveLeft => MoveDto::LeaveLeft,
        Movement::LeaveRight => MoveDto::LeaveRight,
        Movement::LeaveTop => MoveDto::LeaveTop,
        Movement::LeaveBottom => MoveDto::LeaveBottom,
    }
}

fn name_of(kind: EffectKind) -> String {
    let written = serde_json::to_value(kind).unwrap_or_default();
    written.as_str().unwrap_or_default().into()
}

fn guide() -> String {
    let mut text = String::from(
        "Adds, changes or removes an effect of a clip. Send only the values to change. Values, from 0 to 100 unless another range is said, and the usual one:",
    );
    for kind in KINDS {
        let _ = write!(text, " {}:", name_of(kind));
        for setting in kind.settings() {
            let name = serde_json::to_value(setting.parameter).unwrap_or_default();
            let (least, most, usual) = (setting.least, setting.most, setting.usual);
            let name = name.as_str().unwrap_or_default();
            let _ = write!(text, " {name} {usual}");
            if (least, most) != (0.0, 100.0) {
                let _ = write!(text, " ({least}..{most})");
            }
            text.push(',');
        }
        text.pop();
        if !kind.usual_colors().is_empty() {
            let count = kind.usual_colors().len();
            let _ = write!(text, ", {count} color{}", if count > 1 { "s" } else { "" });
        }
        text.push('.');
    }
    text.push_str(
        " background_fill shows a horizontal video whole in a vertical picture over a blurred copy.",
    );
    text
}

pub(super) fn tool() -> ToolSpec {
    spec::<SetEffect>("set_effect", &guide())
}

fn animated(points: &[&EffectValue], easing: Easing, length: TimeCode) -> Result<Animated, String> {
    let mut animated = Animated::Fixed(0.0);
    for point in points {
        let Some(at) = point.at_ms.map(TimeCode::from_millis) else {
            return match points {
                [only] => Ok(Animated::Fixed(only.value)),
                _ => Err("a value that changes needs at_ms in every moment".into()),
            };
        };
        if at < TimeCode::ZERO || at > length {
            return Err(format!("the clip lasts {} ms", length.as_millis()));
        }
        animated = animated.with_keyframe(Keyframe {
            at,
            value: point.value,
            easing,
        });
    }
    Ok(animated)
}

impl Drafting {
    pub(crate) fn with_presets(self, presets: Vec<EffectPreset>) -> Self {
        Self { presets, ..self }
    }

    pub(super) fn dress(&mut self, name: &str, asked: &AdjustClips) -> Result<(), String> {
        if let Some(blend) = asked.blend {
            let clip = self.target(name)?.id;
            self.edit(vec![EditCommand::SetBlend { clip, blend }])?;
        }
        if let Some(asked_movement) = asked.movement {
            let clip = self.target(name)?;
            let at = TimeCode::from_millis(asked.movement_at_ms);
            let style = movement(asked_movement);
            let assets = &self.library.assets;
            let moved = moves::applied(&self.timeline, &clip, assets, style, at);
            self.edit(vec![moved])?;
        }
        if let Some(wanted) = &asked.saved_effects {
            let clip = self.target(name)?;
            let wanted = wanted.trim().to_lowercase();
            let mut known = self.presets.iter();
            let found = known.find(|saved| saved.name.to_lowercase() == wanted);
            let effects = found.map(|saved| renewed(saved.effects.clone()));
            let effects = effects.ok_or_else(|| self.describe_presets())?;
            self.edit(stacked(&clip, effects))?;
        }
        Ok(())
    }

    pub(super) fn describe_presets(&self) -> String {
        let names: Vec<_> = self.presets.iter().map(|saved| &*saved.name).collect();
        if names.is_empty() {
            "there are no saved effects".into()
        } else {
            format!("saved effects: {}", names.join(", "))
        }
    }

    pub(super) fn set_effect(&mut self, request: &SetEffect) -> Result<String, String> {
        let clip = self.target(&request.r#ref)?;
        let mut effects = clip.effects.clone();
        let current = effects
            .iter()
            .position(|effect| effect.kind == request.effect);
        let known = current.map(|index| effects.remove(index));
        if request.remove {
            known.ok_or("the clip does not have this effect")?;
            self.edit(stacked(&clip, effects))?;
            return Ok("ok".into());
        }
        let mut effect = known.unwrap_or_else(|| Effect::new(request.effect));
        let easing = request.curve.easing();
        for EffectValue { name, .. } in &request.values {
            let points = request.values.iter().filter(|value| value.name == *name);
            let points: Vec<_> = points.collect();
            let value = animated(&points, easing, clip.duration)?;
            effect.values.insert(*name, value);
        }
        for (index, text) in request.colors.iter().enumerate() {
            let chosen = self.color(text)?;
            let slot = effect.colors.get_mut(index);
            *slot.ok_or("this effect has fewer colors")? = chosen;
        }
        effect.enabled = request.enabled.unwrap_or(effect.enabled);
        let place = request.position.or(current).unwrap_or(effects.len());
        effects.insert(place.min(effects.len()), effect);
        self.edit(stacked(&clip, effects))?;
        Ok("ok".into())
    }

    pub(super) fn set_transition(&mut self, request: &SetTransition) -> Result<String, String> {
        let clip = self.target(&request.r#ref)?;
        let kind = match &request.style {
            ClipTransition::None => None,
            ClipTransition::Dissolve => Some(TransitionKind::Dissolve),
            ClipTransition::ThroughBlack => Some(TransitionKind::FadeThroughBlack),
            ClipTransition::Slide => Some(TransitionKind::SlideLeft),
            ClipTransition::Other(kind) => Some(*kind),
        };
        let wanted = match request.duration_ms {
            None => TRANSITION,
            Some(millis @ 100..=3000) => TimeCode::from_millis(millis),
            Some(_) => return Err("a transition lasts from 100 to 3000 ms".into()),
        };
        let duration = TimeCode::from_ticks(clip.duration.ticks() / 2).min(wanted);
        let easing = request.curve.easing();
        self.edit(vec![EditCommand::SetTransition {
            clip: clip.id,
            transition: kind.map(|kind| Transition {
                kind,
                duration,
                easing,
            }),
        }])?;
        Ok("ok".into())
    }

    pub(super) fn describe_look(clip: &Clip) -> String {
        let mut text = String::new();
        for effect in &clip.effects {
            let state = if effect.enabled { "" } else { " (off)" };
            let _ = writeln!(text, "  effect: {}{state}", name_of(effect.kind));
        }
        for step in &clip.color_steps {
            let state = if step.enabled { "" } else { " (off)" };
            let _ = writeln!(text, "  color step: {} {}{state}", step.name, step.look);
        }
        if clip.blend != BlendMode::Normal {
            let _ = writeln!(text, "  blend mode: {:?}", clip.blend);
        }
        if let Some(steady) = clip.steady {
            let _ = writeln!(text, "  stabilise: {:.0}", steady.strength * 100.0);
        }
        if let Some(transition) = clip.transition_in {
            let millis = transition.duration.as_millis();
            let _ = writeln!(text, "  transition in: {:?}, {millis} ms", transition.kind);
        }
        text
    }
}
