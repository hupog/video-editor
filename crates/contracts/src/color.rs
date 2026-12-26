use crate::error::Result;
use crate::model::{MaskDto, TimelineDto};
use crate::options::Words;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraLogDto {
    #[default]
    None,
    SLog3,
    CLog3,
    VLog,
    DLog,
}

impl CameraLogDto {
    pub const ALL: [Self; 5] = [Self::None, Self::SLog3, Self::CLog3, Self::VLog, Self::DLog];

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::None => ("Normal", "Normal"),
            Self::SLog3 => ("Sony S-Log3", "Sony S-Log3"),
            Self::CLog3 => ("Canon Log 3", "Canon Log 3"),
            Self::VLog => ("Panasonic V-Log", "Panasonic V-Log"),
            Self::DLog => ("DJI D-Log", "DJI D-Log"),
        };
        Words { spanish, english }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorLineDto {
    Light,
    Red,
    Green,
    Blue,
    HueHue,
    HueSaturation,
    HueLight,
    SaturationSaturation,
}

impl ColorLineDto {
    pub const TONES: [Self; 4] = [Self::Light, Self::Red, Self::Green, Self::Blue];
    pub const CHANGES: [Self; 4] = [
        Self::HueHue,
        Self::HueSaturation,
        Self::HueLight,
        Self::SaturationSaturation,
    ];
    pub const MOST_POINTS: usize = 16;

    pub const fn is_tone(self) -> bool {
        matches!(self, Self::Light | Self::Red | Self::Green | Self::Blue)
    }

    pub const fn goes_by_hue(self) -> bool {
        matches!(self, Self::HueHue | Self::HueSaturation | Self::HueLight)
    }

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::Light => ("Luz", "Light"),
            Self::Red => ("Rojo", "Red"),
            Self::Green => ("Verde", "Green"),
            Self::Blue => ("Azul", "Blue"),
            Self::HueHue => ("Cambiar tono", "Change hue"),
            Self::HueSaturation => ("Saturación por tono", "Saturation by hue"),
            Self::HueLight => ("Luz por tono", "Light by hue"),
            Self::SaturationSaturation => ("Saturación por saturación", "Saturation by saturation"),
        };
        Words { spanish, english }
    }

    pub fn value(self, points: &[[f32; 2]], x: f32) -> f32 {
        if points.is_empty() {
            return if self.is_tone() { x } else { 0.0 };
        }
        let own = points.iter().copied();
        if self.goes_by_hue() {
            let turn = |by: f32| points.iter().map(move |[x, y]| [x + by, *y]);
            let whole: Vec<_> = turn(-1.0).chain(own).chain(turn(1.0)).collect();
            return drawn(&whole, x).clamp(-1.0, 1.0);
        }
        if !self.is_tone() {
            return drawn(points, x).clamp(-1.0, 1.0);
        }
        let first = (points[0][0] > 0.0).then_some([0.0, 0.0]);
        let last = (points[points.len() - 1][0] < 1.0).then_some([1.0, 1.0]);
        let whole: Vec<_> = first.into_iter().chain(own).chain(last).collect();
        drawn(&whole, x).clamp(0.0, 1.0)
    }
}

fn drawn(points: &[[f32; 2]], x: f32) -> f32 {
    let next = points.partition_point(|point| point[0] <= x);
    if next == 0 || next == points.len() {
        return points[next.saturating_sub(1)][1];
    }
    let slope = |index: usize| {
        let ([x0, y0], [x1, y1]) = (points[index], points[index + 1]);
        (y1 - y0) / (x1 - x0)
    };
    let tangent = |index: usize| {
        if index == 0 || index + 1 == points.len() {
            return slope(index.min(points.len() - 2));
        }
        let (left, right) = (slope(index - 1), slope(index));
        if left * right <= 0.0 {
            0.0
        } else {
            2.0 * left * right / (left + right)
        }
    };
    let ([x0, y0], [x1, y1]) = (points[next - 1], points[next]);
    let (width, step) = (x1 - x0, (x - x0) / (x1 - x0));
    let rest = 1.0 - step;
    rest * rest * ((1.0 + 2.0 * step) * y0 + step * width * tangent(next - 1))
        + step * step * ((3.0 - 2.0 * step) * y1 - rest * width * tangent(next))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorCurvesDto {
    pub light: Vec<[f32; 2]>,
    pub red: Vec<[f32; 2]>,
    pub green: Vec<[f32; 2]>,
    pub blue: Vec<[f32; 2]>,
    pub hue_hue: Vec<[f32; 2]>,
    pub hue_saturation: Vec<[f32; 2]>,
    pub hue_light: Vec<[f32; 2]>,
    pub saturation_saturation: Vec<[f32; 2]>,
}

impl ColorCurvesDto {
    pub fn line(&self, line: ColorLineDto) -> &[[f32; 2]] {
        match line {
            ColorLineDto::Light => &self.light,
            ColorLineDto::Red => &self.red,
            ColorLineDto::Green => &self.green,
            ColorLineDto::Blue => &self.blue,
            ColorLineDto::HueHue => &self.hue_hue,
            ColorLineDto::HueSaturation => &self.hue_saturation,
            ColorLineDto::HueLight => &self.hue_light,
            ColorLineDto::SaturationSaturation => &self.saturation_saturation,
        }
    }

    pub const fn line_mut(&mut self, line: ColorLineDto) -> &mut Vec<[f32; 2]> {
        match line {
            ColorLineDto::Light => &mut self.light,
            ColorLineDto::Red => &mut self.red,
            ColorLineDto::Green => &mut self.green,
            ColorLineDto::Blue => &mut self.blue,
            ColorLineDto::HueHue => &mut self.hue_hue,
            ColorLineDto::HueSaturation => &mut self.hue_saturation,
            ColorLineDto::HueLight => &mut self.hue_light,
            ColorLineDto::SaturationSaturation => &mut self.saturation_saturation,
        }
    }

    pub fn has(&self, lines: [ColorLineDto; 4]) -> bool {
        lines.iter().any(|line| !self.line(*line).is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneDto {
    pub hue: f32,
    pub width: f32,
    pub saturation: [f32; 2],
    pub light: [f32; 2],
    pub softness: f32,
    pub inverted: bool,
}

impl Default for ToneDto {
    fn default() -> Self {
        Self {
            hue: 0.0,
            width: 360.0,
            saturation: [0.0, 1.0],
            light: [0.0, 1.0],
            softness: 0.3,
            inverted: false,
        }
    }
}

impl ToneDto {
    pub const SKIN: Self = Self {
        hue: 22.0,
        width: 44.0,
        saturation: [0.15, 0.75],
        light: [0.15, 0.95],
        softness: 0.3,
        inverted: false,
    };
    pub const SKY: Self = Self {
        hue: 210.0,
        width: 70.0,
        saturation: [0.12, 1.0],
        light: [0.25, 1.0],
        softness: 0.3,
        inverted: false,
    };
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorStepDto {
    pub id: Uuid,
    pub name: String,
    pub look: String,
    pub enabled: bool,
    pub strength: f32,
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub shadows: f32,
    pub highlights: f32,
    pub shadow_tint: [f32; 3],
    pub midtone_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
    pub curves: ColorCurvesDto,
    pub tone: Option<ToneDto>,
    pub mask: Option<MaskDto>,
    pub follows: bool,
}

impl Default for ColorStepDto {
    fn default() -> Self {
        Self {
            id: Uuid::now_v7(),
            name: String::new(),
            look: String::new(),
            enabled: true,
            strength: 1.0,
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: 0.0,
            tint: 0.0,
            shadows: 0.0,
            highlights: 0.0,
            shadow_tint: [0.0; 3],
            midtone_tint: [0.0; 3],
            highlight_tint: [0.0; 3],
            curves: ColorCurvesDto::default(),
            tone: None,
            mask: None,
            follows: false,
        }
    }
}

impl ColorStepDto {
    pub const BALANCE: &str = "balance";
    pub const MATCH: &str = "match";
    pub const MOST: usize = 8;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ColorChangeDto {
    Steps { steps: Vec<ColorStepDto> },
    UseLook { content: String, strength: f32 },
    SetCamera { camera: CameraLogDto },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorLookDto {
    pub name: String,
    pub english: Option<String>,
    pub content: String,
}

impl ColorLookDto {
    pub const fn is_own(&self) -> bool {
        self.english.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StillDto {
    pub name: String,
    pub at_ticks: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorSourceDto {
    Clip(Uuid),
    Still(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompareDto {
    pub still: Option<String>,
    pub split: f32,
}

#[async_trait]
pub trait ColorService: Send + Sync {
    async fn color_looks(&self) -> Result<Vec<ColorLookDto>>;
    async fn save_color_look(&self, project: Uuid, clip: Uuid, name: String) -> Result<()>;
    async fn forget_color_look(&self, name: String) -> Result<()>;
    async fn tone_at(
        &self,
        project: Uuid,
        clip: Uuid,
        step: Uuid,
        at_ticks: i64,
        place: [f32; 2],
    ) -> Result<ToneDto>;
    async fn balance_color(
        &self,
        project: Uuid,
        clip: Uuid,
        at_ticks: i64,
    ) -> Result<Arc<TimelineDto>>;
    async fn match_color(
        &self,
        project: Uuid,
        clips: Vec<Uuid>,
        source: ColorSourceDto,
    ) -> Result<Arc<TimelineDto>>;
    async fn follow_with_step(
        &self,
        project: Uuid,
        clip: Uuid,
        step: Uuid,
    ) -> Result<Arc<TimelineDto>>;
    async fn stills(&self, project: Uuid) -> Result<Vec<StillDto>>;
    async fn save_still(&self, project: Uuid, name: String, at_ticks: i64) -> Result<()>;
    async fn forget_still(&self, project: Uuid, name: String) -> Result<()>;
    async fn compare_color(&self, project: Uuid, compared: Option<CompareDto>) -> Result<()>;
    fn show_tone(&self, step: Option<Uuid>);
}
