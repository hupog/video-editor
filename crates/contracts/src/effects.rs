use crate::error::Result;
use crate::model::TransitionStyle;
use crate::options::{Words, option};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn named(id: &str) -> Words {
    option(id).map_or(
        Words {
            spanish: "",
            english: "",
        },
        |option| option.name,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKindDto {
    BackgroundFill,
    GaussianBlur,
    DirectionalBlur,
    ZoomBlur,
    Sharpen,
    Glow,
    Vignette,
    Grain,
    ChromaticAberration,
    Glitch,
    Mirror,
    Tile,
    Crop,
    RoundedCorners,
    Border,
    DropShadow,
    Shake,
    LightLeak,
    Flash,
    Duotone,
    Outline,
}

impl EffectKindDto {
    pub const ALL: [Self; 21] = [
        Self::BackgroundFill,
        Self::GaussianBlur,
        Self::DirectionalBlur,
        Self::ZoomBlur,
        Self::Sharpen,
        Self::Glow,
        Self::Vignette,
        Self::Grain,
        Self::ChromaticAberration,
        Self::Glitch,
        Self::Mirror,
        Self::Tile,
        Self::Crop,
        Self::RoundedCorners,
        Self::Border,
        Self::DropShadow,
        Self::Shake,
        Self::LightLeak,
        Self::Flash,
        Self::Duotone,
        Self::Outline,
    ];

    pub const fn option_id(self) -> &'static str {
        match self {
            Self::BackgroundFill => "effect.background-fill",
            Self::GaussianBlur => "effect.blur",
            Self::DirectionalBlur => "effect.directional-blur",
            Self::ZoomBlur => "effect.zoom-blur",
            Self::Sharpen => "effect.sharpen",
            Self::Glow => "effect.glow",
            Self::Vignette => "effect.shaped-vignette",
            Self::Grain => "effect.grain",
            Self::ChromaticAberration => "effect.chromatic-aberration",
            Self::Glitch => "effect.glitch",
            Self::Mirror => "effect.mirror",
            Self::Tile => "effect.tile",
            Self::Crop => "effect.crop",
            Self::RoundedCorners => "effect.rounded-corners",
            Self::Border => "effect.border",
            Self::DropShadow => "effect.shadow",
            Self::Shake => "effect.shake",
            Self::LightLeak => "effect.light-leak",
            Self::Flash => "effect.flash",
            Self::Duotone => "effect.duotone",
            Self::Outline => "effect.outline",
        }
    }

    pub fn name(self) -> Words {
        named(self.option_id())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveDto {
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

impl MoveDto {
    pub const ALL: [Self; 12] = [
        Self::ZoomIn,
        Self::ZoomOut,
        Self::PunchIn,
        Self::Shake,
        Self::EnterLeft,
        Self::EnterRight,
        Self::EnterTop,
        Self::EnterBottom,
        Self::LeaveLeft,
        Self::LeaveRight,
        Self::LeaveTop,
        Self::LeaveBottom,
    ];

    pub const fn option_id(self) -> &'static str {
        match self {
            Self::ZoomIn => "effect.move-zoom-in",
            Self::ZoomOut => "effect.move-zoom-out",
            Self::PunchIn => "effect.move-punch-in",
            Self::Shake => "effect.move-jolt",
            Self::EnterLeft => "effect.move-enter-left",
            Self::EnterRight => "effect.move-enter-right",
            Self::EnterTop => "effect.move-enter-top",
            Self::EnterBottom => "effect.move-enter-bottom",
            Self::LeaveLeft => "effect.move-leave-left",
            Self::LeaveRight => "effect.move-leave-right",
            Self::LeaveTop => "effect.move-leave-top",
            Self::LeaveBottom => "effect.move-leave-bottom",
        }
    }

    pub fn name(self) -> Words {
        named(self.option_id())
    }
}

impl TransitionStyle {
    pub const ALL: [Self; 22] = [
        Self::Dissolve,
        Self::FadeThroughBlack,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::CoverLeft,
        Self::CoverRight,
        Self::CoverUp,
        Self::CoverDown,
        Self::WipeLeft,
        Self::WipeRight,
        Self::WipeUp,
        Self::WipeDown,
        Self::Iris,
        Self::Zoom,
        Self::Spin,
        Self::WhipPan,
        Self::Glitch,
        Self::FlashWhite,
        Self::DissolveBlur,
        Self::DissolveLight,
    ];

    pub const fn option_id(self) -> &'static str {
        match self {
            Self::Dissolve => "transition.dissolve",
            Self::FadeThroughBlack => "transition.through-black",
            Self::SlideLeft => "transition.push-left",
            Self::SlideRight => "transition.push-right",
            Self::SlideUp => "transition.push-up",
            Self::SlideDown => "transition.push-down",
            Self::CoverLeft => "transition.slide-left",
            Self::CoverRight => "transition.slide-right",
            Self::CoverUp => "transition.slide-up",
            Self::CoverDown => "transition.slide-down",
            Self::WipeLeft => "transition.wipe-left",
            Self::WipeRight => "transition.wipe-right",
            Self::WipeUp => "transition.wipe-up",
            Self::WipeDown => "transition.wipe-down",
            Self::Iris => "transition.iris",
            Self::Zoom => "transition.zoom",
            Self::Spin => "transition.spin",
            Self::WhipPan => "transition.whip-pan",
            Self::Glitch => "transition.glitch",
            Self::FlashWhite => "transition.flash",
            Self::DissolveBlur => "transition.blur",
            Self::DissolveLight => "transition.light-dissolve",
        }
    }

    pub fn name(self) -> Words {
        named(self.option_id())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendDto {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    Add,
    Darken,
    Lighten,
    Difference,
}

impl BlendDto {
    pub const ALL: [Self; 9] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::SoftLight,
        Self::Add,
        Self::Darken,
        Self::Lighten,
        Self::Difference,
    ];

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::Normal => ("Normal", "Normal"),
            Self::Multiply => ("Multiplicar", "Multiply"),
            Self::Screen => ("Trama", "Screen"),
            Self::Overlay => ("Superponer", "Overlay"),
            Self::SoftLight => ("Luz suave", "Soft light"),
            Self::Add => ("Sumar", "Add"),
            Self::Darken => ("Oscurecer", "Darken"),
            Self::Lighten => ("Aclarar", "Lighten"),
            Self::Difference => ("Diferencia", "Difference"),
        };
        Words { spanish, english }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectParameterDto {
    Amount,
    Size,
    Softness,
    Threshold,
    Opacity,
    Shade,
    Angle,
    Distance,
    Speed,
    Count,
    Position,
    X,
    Y,
    Left,
    Right,
    Top,
    Bottom,
}

impl EffectParameterDto {
    pub const ALL: [Self; 17] = [
        Self::Amount,
        Self::Size,
        Self::Softness,
        Self::Threshold,
        Self::Opacity,
        Self::Shade,
        Self::Angle,
        Self::Distance,
        Self::Speed,
        Self::Count,
        Self::Position,
        Self::X,
        Self::Y,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
    ];

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::Amount => ("Intensidad", "Amount"),
            Self::Size => ("Tamaño", "Size"),
            Self::Softness => ("Suavidad", "Softness"),
            Self::Threshold => ("Umbral", "Threshold"),
            Self::Opacity => ("Opacidad", "Opacity"),
            Self::Shade => ("Oscurecer", "Darken"),
            Self::Angle => ("Ángulo", "Angle"),
            Self::Distance => ("Distancia", "Distance"),
            Self::Speed => ("Rapidez", "Speed"),
            Self::Count => ("Copias", "Copies"),
            Self::Position => ("Posición", "Position"),
            Self::X => ("Centro X", "Center X"),
            Self::Y => ("Centro Y", "Center Y"),
            Self::Left => ("Izquierda", "Left"),
            Self::Right => ("Derecha", "Right"),
            Self::Top => ("Arriba", "Top"),
            Self::Bottom => ("Abajo", "Bottom"),
        };
        Words { spanish, english }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectValueDto {
    pub parameter: EffectParameterDto,
    pub value: f32,
    pub least: f32,
    pub most: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectDto {
    pub id: Uuid,
    pub kind: EffectKindDto,
    pub enabled: bool,
    pub values: Vec<EffectValueDto>,
    pub colors: Vec<[u8; 3]>,
}

impl EffectDto {
    pub fn value(&self, parameter: EffectParameterDto) -> Option<&EffectValueDto> {
        self.values
            .iter()
            .find(|value| value.parameter == parameter)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EffectChangeDto {
    Add {
        kind: EffectKindDto,
    },
    Remove {
        effect: Uuid,
    },
    Place {
        effect: Uuid,
        position: usize,
    },
    Enable {
        effect: Uuid,
        enabled: bool,
    },
    SetValue {
        effect: Uuid,
        parameter: EffectParameterDto,
        value: f32,
    },
    SetColor {
        effect: Uuid,
        index: usize,
        color: [u8; 3],
    },
    Use {
        content: String,
    },
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectPresetDto {
    pub name: String,
    pub kinds: Vec<EffectKindDto>,
    pub content: String,
}

#[async_trait]
pub trait EffectPresetService: Send + Sync {
    async fn effect_presets(&self) -> Result<Vec<EffectPresetDto>>;
    async fn save_effect_preset(&self, project: Uuid, clip: Uuid, name: String) -> Result<()>;
    async fn forget_effect_preset(&self, name: String) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_transition_and_move_is_in_the_catalogue() {
        let effects = EffectKindDto::ALL.map(EffectKindDto::option_id);
        let moves = MoveDto::ALL.map(MoveDto::option_id);
        let transitions = TransitionStyle::ALL.map(TransitionStyle::option_id);
        for id in effects.iter().chain(&moves).chain(&transitions) {
            assert!(option(id).is_some(), "{id} is missing");
        }
    }
}
