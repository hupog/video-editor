use super::{Drafting, TRANSITION, color, parse, spec};
use crate::effects::renewed;
use crate::moves;
use contracts::MoveDto;
use domain::{
    Animated, Asset, BlendMode, Clip, Easing, EditCommand, Effect, EffectKind, EffectParameter,
    EffectPreset, Handles, Keyframe, TimeCode, ToolSpec, Transition, TransitionKind,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write;

const KINDS: [EffectKind; 20] = [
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
];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Pace {
    #[default]
    Linear,
    Smooth,
    Hold,
    EaseIn,
    EaseOut,
}

impl Pace {
    fn easing(self, handles: Option<Handles>) -> Easing {
        match (handles, self) {
            (Some(handles), _) => Easing::Custom(handles),
            (None, Self::Linear) => Easing::Linear,
            (None, Self::Smooth) => Easing::Smooth,
            (None, Self::Hold) => Easing::Hold,
            (None, Self::EaseIn) => Easing::EaseIn,
            (None, Self::EaseOut) => Easing::EaseOut,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EffectValue {
    name: EffectParameter,
    value: f32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetEffect {
    r#ref: String,
    effect: EffectKind,
    #[schemars(description = "Only the values to change; the others keep their usual value.")]
    #[serde(default)]
    values: Vec<EffectValue>,
    #[schemars(description = "Colors as #RRGGBB, for the effects that have them.")]
    #[serde(default)]
    colors: Vec<String>,
    #[schemars(description = "Order in the list, 0 is applied first. Omit it for the end.")]
    #[serde(default)]
    position: Option<usize>,
    #[schemars(description = "False switches the effect off without removing it.")]
    #[serde(default)]
    enabled: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Point {
    #[schemars(description = "Milliseconds from the start of the clip.")]
    at_ms: i64,
    value: f32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AnimateEffect {
    r#ref: String,
    effect: EffectKind,
    name: EffectParameter,
    points: Vec<Point>,
    #[serde(default)]
    curve: Pace,
    #[schemars(
        description = "Own curve in percent, instead of curve: x from 0 to 100, y from -100 to 200."
    )]
    #[serde(default)]
    handles: Option<Handles>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RemoveEffects {
    r#ref: String,
    #[schemars(description = "Effects to remove. Use an empty list to remove all of them.")]
    effects: Vec<EffectKind>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetBlend {
    r#ref: String,
    mode: BlendMode,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Movement {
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
#[serde(deny_unknown_fields)]
struct MovePicture {
    r#ref: String,
    movement: Movement,
    #[schemars(
        description = "Only for punch_in and shake: milliseconds from the start of the clip."
    )]
    #[serde(default)]
    at_ms: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UseSavedEffects {
    r#ref: String,
    name: String,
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
            Slide,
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
        "Adds an effect to a clip, or changes it if the clip already has it. Values of each effect:",
    );
    for kind in KINDS {
        let _ = write!(text, " {}:", name_of(kind));
        for setting in kind.settings() {
            let name = serde_json::to_value(setting.parameter).unwrap_or_default();
            let _ = write!(
                text,
                " {} {}..{} (usual {}),",
                name.as_str().unwrap_or_default(),
                setting.least,
                setting.most,
                setting.usual
            );
        }
        text.pop();
        if !kind.usual_colors().is_empty() {
            let _ = write!(text, ", {} color(s)", kind.usual_colors().len());
        }
        text.push('.');
    }
    text.push_str(
        " background_fill shows a horizontal video whole in a vertical picture over a blurred copy.",
    );
    text
}

pub(super) fn tools() -> Vec<ToolSpec> {
    vec![
        spec::<SetEffect>("set_effect", &guide()),
        spec::<AnimateEffect>(
            "animate_effect",
            "Makes a value of an effect of the clip change with time.",
        ),
        spec::<RemoveEffects>("remove_effects", "Removes effects from a clip."),
        spec::<SetBlend>(
            "set_blend",
            "Chooses how a clip mixes with what is below it.",
        ),
        spec::<MovePicture>(
            "move_picture",
            "Gives a clip a ready-made movement: slow zoom, sudden zoom, shake, or coming in and going out of the screen.",
        ),
        spec::<UseSavedEffects>(
            "use_saved_effects",
            "Puts on a clip the effects that the user saved under a name, in place of the ones it has.",
        ),
    ]
}

impl Drafting {
    pub(crate) fn with_effects(self, presets: Vec<EffectPreset>, media: Vec<Asset>) -> Self {
        Self {
            presets,
            media,
            ..self
        }
    }

    pub(super) fn call_effects(&mut self, name: &str, input: &Value) -> Result<String, String> {
        match name {
            "set_effect" => self.set_effect(&parse(input)?),
            "animate_effect" => self.animate_effect(&parse(input)?),
            "remove_effects" => {
                let request: RemoveEffects = parse(input)?;
                let clip = self.find(&request.r#ref)?;
                let mut effects = clip.effects.clone();
                let all = request.effects.is_empty();
                effects.retain(|effect| !all && !request.effects.contains(&effect.kind));
                self.replace_effects(&clip, effects)
            }
            "set_blend" => {
                let request: SetBlend = parse(input)?;
                let clip = self.find(&request.r#ref)?.id;
                let blend = request.mode;
                self.edit(vec![EditCommand::SetBlend { clip, blend }])?;
                Ok("ok".into())
            }
            "move_picture" => {
                let request: MovePicture = parse(input)?;
                let clip = self.find(&request.r#ref)?;
                let at = TimeCode::from_millis(request.at_ms);
                let style = movement(request.movement);
                let moved = moves::applied(&self.timeline, &clip, &self.media, style, at);
                self.edit(vec![moved])?;
                Ok("ok".into())
            }
            "use_saved_effects" => {
                let request: UseSavedEffects = parse(input)?;
                let clip = self.find(&request.r#ref)?;
                let wanted = request.name.trim().to_lowercase();
                let mut known = self.presets.iter();
                let found = known.find(|saved| saved.name.to_lowercase() == wanted);
                let effects = found.map(|saved| renewed(saved.effects.clone()));
                let effects = effects.ok_or_else(|| self.describe_presets())?;
                self.replace_effects(&clip, effects)
            }
            _ => Err(format!("unknown tool {name}")),
        }
    }

    pub(super) fn describe_presets(&self) -> String {
        let names: Vec<_> = self.presets.iter().map(|saved| &*saved.name).collect();
        if names.is_empty() {
            "there are no saved effects".into()
        } else {
            format!("saved effects: {}", names.join(", "))
        }
    }

    fn replace_effects(&mut self, clip: &Clip, effects: Vec<Effect>) -> Result<String, String> {
        let clip = clip.id;
        self.edit(vec![EditCommand::SetEffects { clip, effects }])?;
        Ok("ok".into())
    }

    fn set_effect(&mut self, request: &SetEffect) -> Result<String, String> {
        let clip = self.find(&request.r#ref)?;
        let mut effects = clip.effects.clone();
        let current = effects
            .iter()
            .position(|effect| effect.kind == request.effect);
        let mut effect = current.map_or_else(
            || Effect::new(request.effect),
            |index| effects.remove(index),
        );
        for EffectValue { name, value } in &request.values {
            effect.values.insert(*name, Animated::Fixed(*value));
        }
        for (index, text) in request.colors.iter().enumerate() {
            let chosen = color(text)?;
            let slot = effect.colors.get_mut(index);
            *slot.ok_or("this effect has fewer colors")? = chosen;
        }
        effect.enabled = request.enabled.unwrap_or(effect.enabled);
        let place = request.position.or(current).unwrap_or(effects.len());
        effects.insert(place.min(effects.len()), effect);
        self.replace_effects(&clip, effects)
    }

    fn animate_effect(&mut self, request: &AnimateEffect) -> Result<String, String> {
        let clip = self.find(&request.r#ref)?;
        let mut effects = clip.effects.clone();
        let effect = effects
            .iter_mut()
            .find(|effect| effect.kind == request.effect)
            .ok_or("the clip does not have this effect; use set_effect first")?;
        let easing = request.curve.easing(request.handles);
        let frames = request.points.iter().map(|point| Keyframe {
            at: TimeCode::from_millis(point.at_ms),
            value: point.value,
            easing,
        });
        let length = clip.duration;
        let mut animated = Animated::Fixed(0.0);
        for frame in frames {
            if frame.at < TimeCode::ZERO || frame.at > length {
                return Err(format!("the clip lasts {} ms", length.as_millis()));
            }
            animated = animated.with_keyframe(frame);
        }
        if animated == Animated::Fixed(0.0) {
            return Err("no points were given".into());
        }
        effect.values.insert(request.name, animated);
        self.replace_effects(&clip, effects)
    }

    pub(super) fn set_transition(&mut self, request: &SetTransition) -> Result<String, String> {
        let clip = self.find(&request.r#ref)?;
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
        let easing = request.curve.easing(None);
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
        if clip.blend != BlendMode::Normal {
            let _ = writeln!(text, "  blend mode: {:?}", clip.blend);
        }
        if let Some(transition) = clip.transition_in {
            let millis = transition.duration.as_millis();
            let _ = writeln!(text, "  transition in: {:?}, {millis} ms", transition.kind);
        }
        text
    }
}
