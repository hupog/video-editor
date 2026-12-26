use crate::model::TextStyleDto;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlignDto {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextShadowDto {
    pub color: [u8; 3],
    pub opacity: f32,
    pub distance: f32,
    pub blur: f32,
    pub angle: f32,
}

impl TextShadowDto {
    pub const USUAL: Self = Self {
        color: [0; 3],
        opacity: 0.6,
        distance: 0.08,
        blur: 0.12,
        angle: 45.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextBoxDto {
    pub color: [u8; 3],
    pub opacity: f32,
    pub padding: f32,
    pub roundness: f32,
}

impl TextBoxDto {
    pub const USUAL: Self = Self {
        color: [0; 3],
        opacity: 0.7,
        padding: 0.35,
        roundness: 0.3,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionKindDto {
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Typewriter,
    WordByWord,
    Pop,
    Zoom,
}

impl MotionKindDto {
    pub const ALL: [Self; 9] = [
        Self::Fade,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::Typewriter,
        Self::WordByWord,
        Self::Pop,
        Self::Zoom,
    ];

    pub const fn needs_text(self) -> bool {
        matches!(self, Self::Typewriter | Self::WordByWord)
    }

    pub const fn usual_ticks(self) -> i64 {
        let millis = if self.needs_text() { 1200 } else { 500 };
        crate::model::TICKS_PER_SECOND / 1000 * millis
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionDto {
    pub kind: MotionKindDto,
    pub duration_ticks: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountDto {
    pub from: i32,
    pub to: i32,
    #[serde(default)]
    pub clock: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicDto {
    pub design: Option<Box<TextStyleDto>>,
    pub entrance: Option<MotionDto>,
    pub exit: Option<MotionDto>,
    pub count: Option<CountDto>,
    pub rolls: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKindDto {
    Rectangle,
    Ellipse,
    Line,
    Arrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeOutlineDto {
    pub color: [u8; 3],
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeDto {
    pub kind: ShapeKindDto,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub roundness: f32,
    pub fill: Option<[u8; 3]>,
    #[serde(default)]
    pub outline: Option<ShapeOutlineDto>,
    #[serde(default)]
    pub fills_up: bool,
}

impl ShapeDto {
    pub const FILL: [u8; 3] = [255, 213, 46];

    pub const fn new(kind: ShapeKindDto) -> Self {
        let (width, height, roundness) = match kind {
            ShapeKindDto::Rectangle => (0.5, 0.3, 0.0),
            ShapeKindDto::Ellipse => (0.4, 0.4, 0.0),
            ShapeKindDto::Line => (0.6, 0.012, 1.0),
            ShapeKindDto::Arrow => (0.4, 0.16, 0.0),
        };
        Self {
            kind,
            width,
            height,
            roundness,
            fill: Some(Self::FILL),
            outline: None,
            fills_up: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReadyGraphicDto {
    LowerThird { name: String, role: String },
    Credits { text: String },
    Counter { from: i32, to: i32 },
    ProgressBar,
}
