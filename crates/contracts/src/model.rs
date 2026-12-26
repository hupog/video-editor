use crate::brand::BrandFileDto;
use crate::color::{CameraLogDto, ColorChangeDto, ColorStepDto};
use crate::effects::{BlendDto, EffectChangeDto, EffectDto, EffectParameterDto, MoveDto};
use crate::error::ServiceError;
use crate::examples::ExampleChoiceDto;
use crate::formats::{ExportSettingsDto, FileFormatDto, FrameRateDto};
use crate::graphics::{
    GraphicDto, MotionDto, ReadyGraphicDto, ShapeDto, TextAlignDto, TextBoxDto, TextShadowDto,
};
use crate::montage::{ClipDetailsDto, LimitDto, MontageDto, TintDto};
use crate::nesting::NestedDto;
use crate::platforms::PlatformDto;
use crate::posts::PostDto;
use crate::sound::SoundEffectsDto;
use crate::subtitles::SubtitleOutputDto;
use crate::voice::VoiceScriptDto;
use crate::web::CreditDto;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const TICKS_PER_SECOND: i64 = 705_600_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent fact about the file"
)]
pub struct AssetDto {
    pub id: Uuid,
    pub path: String,
    pub duration_ticks: Option<i64>,
    pub width: u32,
    pub height: u32,
    pub has_video: bool,
    pub has_audio: bool,
    pub analyzed: bool,
    pub available: bool,
    #[serde(default)]
    pub credit: Option<CreditDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentDto {
    pub start_ticks: i64,
    pub end_ticks: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisDto {
    pub language: String,
    pub segments: Vec<SegmentDto>,
    pub silences: usize,
    pub scene_cuts: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefDto {
    pub text: String,
    pub min_seconds: u32,
    pub max_seconds: u32,
    #[serde(default)]
    pub example: ExampleChoiceDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiRequestDto {
    Draft {
        brief: BriefDto,
    },
    Change {
        request: String,
    },
    Script {
        brief: BriefDto,
    },
    Post {
        platform: PlatformDto,
        language: LanguageDto,
    },
    ChangeWithin {
        request: String,
        limit: LimitDto,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorialProfileDto {
    pub content_types: Vec<String>,
    pub audiences: Vec<String>,
    pub goals: Vec<String>,
    pub contexts: Vec<String>,
    pub tones: Vec<String>,
    pub notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiConnectionDto {
    Local,
    ClaudePlan,
    ChatGptPlan,
    ClaudeKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiModelDto {
    pub connection: AiConnectionDto,
    pub model: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSettingsDto {
    pub drafts: Option<AiModelDto>,
    pub changes: Option<AiModelDto>,
    #[serde(default)]
    pub posts: Option<AiModelDto>,
}

impl AiSettingsDto {
    pub const fn is_off(&self) -> bool {
        self.drafts.is_none() && self.changes.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackType {
    Video,
    Audio,
    Caption,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionLook {
    Block,
    Karaoke,
    Word,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HabitDto {
    CaptionStyle(CaptionLook),
    NoCaptions,
    NoTitles,
    Spelling { heard: String, written: String },
    Transition(TransitionStyle),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceDto {
    pub habit: HabitDto,
    pub seen: usize,
    pub needed: usize,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClipKind {
    Asset {
        asset_id: Uuid,
        source_start_ticks: i64,
    },
    Title {
        text: String,
    },
    Adjustment,
    Caption {
        text: String,
        style: CaptionLook,
    },
    Nested {
        sequence: Uuid,
        source_start_ticks: i64,
    },
    Shape {
        shape: ShapeDto,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskShapeDto {
    Rectangle,
    Ellipse,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskDto {
    pub shape: MaskShapeDto,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub feather: f32,
    pub inverted: bool,
}

impl MaskDto {
    pub const fn new(shape: MaskShapeDto) -> Self {
        Self {
            shape,
            x: 0.5,
            y: 0.5,
            width: 0.6,
            height: 0.6,
            feather: 0.1,
            inverted: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LutDto {
    pub path: String,
    pub strength: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipDto {
    pub id: Uuid,
    pub start_ticks: i64,
    pub duration_ticks: i64,
    pub kind: ClipKind,
    pub link_id: Option<Uuid>,
    pub disabled: bool,
    pub speed_percent: f32,
    pub look: LookDto,
    pub color: ColorDto,
    pub lut: Option<LutDto>,
    pub mask: Option<MaskDto>,
    pub volume: VolumeDto,
    pub transition: Option<TransitionDto>,
    pub keyframes: Vec<KeyframeDto>,
    #[serde(default)]
    pub effects: Vec<EffectDto>,
    #[serde(default)]
    pub blend: BlendDto,
    pub details: ClipDetailsDto,
    #[serde(default)]
    pub color_steps: Vec<ColorStepDto>,
    #[serde(default)]
    pub camera: CameraLogDto,
    pub graphic: GraphicDto,
}

impl ClipDto {
    pub const fn contains(&self, at_ticks: i64) -> bool {
        self.start_ticks <= at_ticks && at_ticks < self.start_ticks + self.duration_ticks
    }

    pub fn is_animated(&self, property: LookProperty) -> bool {
        self.keyframes_of(property).next().is_some()
    }

    pub fn keyframes_of(&self, property: LookProperty) -> impl Iterator<Item = &KeyframeDto> {
        self.keyframes
            .iter()
            .filter(move |keyframe| keyframe.property == property)
    }

    pub fn value_at(&self, property: LookProperty, at_ticks: i64) -> f32 {
        let before = self
            .keyframes_of(property)
            .take_while(|keyframe| keyframe.at_ticks <= at_ticks)
            .last();
        let after = self
            .keyframes_of(property)
            .find(|keyframe| keyframe.at_ticks > at_ticks);
        match (before, after) {
            (Some(from), Some(to)) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_precision_loss,
                    reason = "interpolation needs no more than f32 precision"
                )]
                let progress = ((at_ticks - from.at_ticks) as f64
                    / (to.at_ticks - from.at_ticks) as f64) as f32;
                from.value + (to.value - from.value) * from.curve.ease(progress)
            }
            (Some(only), None) | (None, Some(only)) => only.value,
            (None, None) => match property {
                LookProperty::X => self.look.x,
                LookProperty::Y => self.look.y,
                LookProperty::Scale => self.look.scale,
                LookProperty::Rotation => self.look.rotation_degrees,
                LookProperty::Opacity => self.look.opacity,
                LookProperty::MaskX => self.mask.map_or(0.0, |mask| mask.x),
                LookProperty::MaskY => self.mask.map_or(0.0, |mask| mask.y),
                LookProperty::MaskWidth => self.mask.map_or(0.0, |mask| mask.width),
                LookProperty::MaskHeight => self.mask.map_or(0.0, |mask| mask.height),
                LookProperty::Effect(effect, parameter) => self
                    .effects
                    .iter()
                    .find(|found| found.id == effect)
                    .and_then(|found| found.value(parameter))
                    .map_or(0.0, |found| found.value),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormatDto {
    Vertical,
    Square,
    Horizontal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportDto {
    pub output: String,
    pub formats: Vec<FormatDto>,
    pub social_loudness: bool,
    #[serde(default)]
    pub platform: Option<PlatformDto>,
    #[serde(default)]
    pub settings: ExportSettingsDto,
    pub subtitles: SubtitleOutputDto,
}

impl ExportDto {
    pub fn replaceable_subtitles(&self) -> Option<PathBuf> {
        let format = self.subtitles.file()?;
        let video = Path::new(&self.output);
        let own = self.settings.file.extension();
        let is_as_asked = own.is_empty()
            || video
                .extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(own));
        let is_alone = self.platform.is_none() && self.formats.len() <= 1;
        let is_still = self.settings.file == FileFormatDto::Still;
        (is_as_asked && is_alone && !is_still).then(|| video.with_extension(format.extension()))
    }
}

impl FormatDto {
    pub const ALL: [Self; 3] = [Self::Vertical, Self::Square, Self::Horizontal];

    pub const fn size(self) -> (u32, u32) {
        match self {
            Self::Vertical => (1080, 1920),
            Self::Square => (1080, 1080),
            Self::Horizontal => (1920, 1080),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Vertical => "9:16",
            Self::Square => "1:1",
            Self::Horizontal => "16:9",
        }
    }

    pub const fn file_suffix(self) -> &'static str {
        match self {
            Self::Vertical => "9x16",
            Self::Square => "1x1",
            Self::Horizontal => "16x9",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LookProperty {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
    MaskX,
    MaskY,
    MaskWidth,
    MaskHeight,
    Effect(Uuid, EffectParameterDto),
}

impl LookProperty {
    pub const fn is_of_mask(self) -> bool {
        matches!(
            self,
            Self::MaskX | Self::MaskY | Self::MaskWidth | Self::MaskHeight
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Curve {
    #[default]
    Linear,
    Smooth,
    Hold,
    EaseIn,
    EaseOut,
    Custom([i16; 4]),
}

impl Curve {
    pub const fn is_shaped(self) -> bool {
        matches!(self, Self::EaseIn | Self::EaseOut | Self::Custom(_))
    }

    pub const fn handles(self) -> [i16; 4] {
        match self {
            Self::Linear => [33, 33, 67, 67],
            Self::Hold => [100, 0, 100, 0],
            Self::Smooth => [33, 0, 67, 100],
            Self::EaseIn => [42, 0, 100, 100],
            Self::EaseOut => [0, 0, 58, 100],
            Self::Custom(handles) => handles,
        }
    }

    pub fn ease(self, progress: f32) -> f32 {
        match self {
            Self::Linear => return progress,
            Self::Hold => return 0.0,
            Self::Smooth => return progress * progress * (3.0 - 2.0 * progress),
            Self::EaseIn | Self::EaseOut | Self::Custom(_) => {}
        }
        let [x1, y1, x2, y2] = self.handles().map(|part| f32::from(part) / 100.0);
        let along = |first: f32, second: f32, step: f32| {
            let rest = 1.0 - step;
            3.0 * rest * rest * step * first
                + 3.0 * rest * step * step * second
                + step * step * step
        };
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..20 {
            let middle = f32::midpoint(low, high);
            if along(x1, x2, middle) < progress {
                low = middle;
            } else {
                high = middle;
            }
        }
        along(y1, y2, f32::midpoint(low, high))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyframeDto {
    pub property: LookProperty,
    pub at_ticks: i64,
    pub value: f32,
    pub curve: Curve,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LookDto {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation_degrees: f32,
    pub opacity: f32,
}

impl Default for LookDto {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyDto {
    #[default]
    None,
    Green,
    Blue,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorDto {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub shadows: f32,
    pub highlights: f32,
    pub vignette: f32,
    pub pixelate: f32,
    pub key: KeyDto,
    pub key_strength: f32,
    pub shadow_tint: [f32; 3],
    pub midtone_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
    pub curve: [f32; 5],
}

impl Default for ColorDto {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: 0.0,
            shadows: 0.0,
            highlights: 0.0,
            vignette: 0.0,
            pixelate: 0.0,
            key: KeyDto::None,
            key_strength: 0.5,
            shadow_tint: [0.0; 3],
            midtone_tint: [0.0; 3],
            highlight_tint: [0.0; 3],
            curve: [0.0; 5],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VolumeDto {
    pub gain_db: f32,
    pub fade_in_ticks: i64,
    pub fade_out_ticks: i64,
    pub duck_db: f32,
    pub clean_voice: bool,
    #[serde(default)]
    pub effects: SoundEffectsDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionStyle {
    Dissolve,
    FadeThroughBlack,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionDto {
    pub style: TransitionStyle,
    pub duration_ticks: i64,
    #[serde(default)]
    pub curve: Curve,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches that users toggle one by one"
)]
pub struct TrackDto {
    pub id: Uuid,
    pub kind: TrackType,
    pub name: String,
    pub locked: bool,
    pub muted: bool,
    pub solo: bool,
    pub hidden: bool,
    pub gain_db: f32,
    pub effects: SoundEffectsDto,
    pub clips: Vec<ClipDto>,
}

impl TrackDto {
    pub const fn command(&self) -> TimelineCommandDto {
        TimelineCommandDto::SetTrack {
            track: self.id,
            locked: self.locked,
            muted: self.muted,
            solo: self.solo,
            hidden: self.hidden,
            gain_db: self.gain_db,
            effects: self.effects,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadDto {
    Running { done_bytes: u64 },
    Ready { path: String },
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent fact about the edit"
)]
pub struct TimelineDto {
    pub project_id: Uuid,
    pub revision: u64,
    pub width: u32,
    pub height: u32,
    pub frame_ticks: i64,
    pub duration_ticks: i64,
    pub tracks: Vec<TrackDto>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub markers: Vec<MarkerDto>,
    pub text_style: TextStyleDto,
    #[serde(default)]
    pub nested: Vec<NestedDto>,
    #[serde(default)]
    pub is_branded: bool,
    #[serde(default)]
    pub has_brand_clips: bool,
    #[serde(default)]
    pub missing_font: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyleDto {
    pub fill: [u8; 3],
    pub accent: [u8; 3],
    pub size: f32,
    pub caption_height: f32,
    pub font: Option<BrandFileDto>,
    pub outline: [u8; 3],
    pub outline_width: f32,
    pub shadow: Option<TextShadowDto>,
    pub background: Option<TextBoxDto>,
    pub align: TextAlignDto,
    pub letter_spacing: f32,
    pub line_spacing: f32,
    pub rest_size: f32,
    pub line_letters: Option<u8>,
    pub caption_lines: u8,
}

impl Default for TextStyleDto {
    fn default() -> Self {
        Self {
            fill: [255, 255, 255],
            accent: [255, 213, 46],
            size: 1.0,
            caption_height: 0.74,
            font: None,
            outline: [0; 3],
            outline_width: 0.09,
            shadow: None,
            background: None,
            align: TextAlignDto::Center,
            letter_spacing: 0.0,
            line_spacing: 1.0,
            rest_size: 1.0,
            line_letters: None,
            caption_lines: 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerDto {
    pub id: Uuid,
    pub at_ticks: i64,
    pub label: String,
    pub note: String,
    pub tint: Option<TintDto>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackStateDto {
    pub playing: bool,
    pub position_ticks: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbnailDto {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub const WAVEFORM_PEAKS_PER_SECOND: u32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipEdge {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimStyle {
    Normal,
    Ripple,
    Roll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceMode {
    Insert,
    Overwrite,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TimelineCommandDto {
    PlaceAsset {
        asset: Uuid,
        source_start_ticks: i64,
        duration_ticks: i64,
        track: Option<Uuid>,
        at_ticks: i64,
        mode: PlaceMode,
    },
    PlaceTitle {
        text: String,
        at_ticks: i64,
        duration_ticks: i64,
    },
    PlaceAdjustment {
        at_ticks: i64,
        duration_ticks: i64,
    },
    PasteClips {
        content: String,
        at_ticks: i64,
        mode: PlaceMode,
    },
    CreateCaptions,
    SplitAll {
        at_ticks: i64,
    },
    CloseGap {
        track: Uuid,
        at_ticks: i64,
    },
    SetSpeed {
        clip: Uuid,
        percent: f32,
    },
    SetLook {
        clip: Uuid,
        look: LookDto,
    },
    SetKeyframe {
        clip: Uuid,
        keyframe: KeyframeDto,
    },
    RemoveKeyframe {
        clip: Uuid,
        property: LookProperty,
        at_ticks: i64,
    },
    SetCaptionLook {
        clip: Uuid,
        look: CaptionLook,
    },
    SetTextStyle {
        style: TextStyleDto,
    },
    SetFormat {
        format: FormatDto,
    },
    SetCanvas {
        width: u32,
        height: u32,
        frame_rate: Option<FrameRateDto>,
    },
    SetColor {
        clip: Uuid,
        color: ColorDto,
    },
    SetLut {
        clip: Uuid,
        lut: Option<LutDto>,
    },
    SetMask {
        clip: Uuid,
        mask: Option<MaskDto>,
    },
    HoldMask {
        clip: Uuid,
        at_ticks: i64,
    },
    SetVolume {
        clip: Uuid,
        volume: VolumeDto,
    },
    SetTransition {
        clip: Uuid,
        transition: Option<TransitionDto>,
    },
    SetText {
        clip: Uuid,
        text: String,
    },
    SetDisabled {
        clips: Vec<Uuid>,
        disabled: bool,
    },
    Link {
        clips: Vec<Uuid>,
    },
    Unlink {
        clips: Vec<Uuid>,
    },
    AddTrack {
        kind: TrackType,
    },
    RemoveTrack {
        track: Uuid,
    },
    SetTrack {
        track: Uuid,
        locked: bool,
        muted: bool,
        solo: bool,
        hidden: bool,
        gain_db: f32,
        #[serde(default)]
        effects: SoundEffectsDto,
    },
    AddMarker {
        at_ticks: i64,
        label: String,
    },
    RemoveMarker {
        marker: Uuid,
    },
    RemoveClips {
        clips: Vec<Uuid>,
        ripple: bool,
    },
    Split {
        clip: Uuid,
        at_ticks: i64,
    },
    Trim {
        clip: Uuid,
        edge: ClipEdge,
        delta_ticks: i64,
        style: TrimStyle,
    },
    Move {
        clips: Vec<Uuid>,
        delta_ticks: i64,
        track: Option<Uuid>,
        mode: PlaceMode,
    },
    Slip {
        clip: Uuid,
        delta_ticks: i64,
    },
    Slide {
        clip: Uuid,
        delta_ticks: i64,
    },
    SwitchAngle {
        track: Uuid,
        at_ticks: i64,
    },
    Nest {
        clips: Vec<Uuid>,
    },
    Unnest {
        clip: Uuid,
    },
    ChangeEffects {
        clip: Uuid,
        change: EffectChangeDto,
    },
    ChangeColor {
        clips: Vec<Uuid>,
        change: ColorChangeDto,
    },
    SetBlend {
        clip: Uuid,
        blend: BlendDto,
    },
    ApplyMove {
        clip: Uuid,
        style: MoveDto,
        at_ticks: i64,
    },
    InNested {
        sequence: Uuid,
        commands: Vec<TimelineCommandDto>,
    },
    UseTextTemplate {
        style: TextStyleDto,
        captions: CaptionLook,
    },
    Montage {
        edit: MontageDto,
    },
    SetGraphic {
        clip: Uuid,
        graphic: GraphicDto,
    },
    SetMotion {
        clip: Uuid,
        entrance: Option<MotionDto>,
        exit: Option<MotionDto>,
        whole_track: bool,
    },
    SetShape {
        clip: Uuid,
        shape: ShapeDto,
    },
    PlaceSticker {
        asset: Uuid,
        at_ticks: i64,
        duration_ticks: i64,
    },
    PlaceShape {
        shape: ShapeDto,
        at_ticks: i64,
        duration_ticks: i64,
    },
    PlaceGraphic {
        graphic: ReadyGraphicDto,
        at_ticks: i64,
    },
    FitCaptions {
        line_letters: Option<u8>,
        lines: u8,
    },
    SplitCaption {
        clip: Uuid,
        at_ticks: Option<i64>,
    },
    JoinCaption {
        clip: Uuid,
    },
    SetCaptionTimes {
        clip: Uuid,
        start_ticks: i64,
        end_ticks: i64,
    },
    SetSteadiness {
        clip: Uuid,
        strength_percent: Option<f32>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobId(pub Uuid);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Import,
    Analysis,
    Draft,
    Refinement,
    Export,
    Preview,
    Download,
    Script,
    Voice,
    Multicam,
    Example,
    Post,
    Stabilisation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobOutcome {
    AssetsImported {
        assets: Vec<Uuid>,
    },
    AssetAnalyzed {
        asset: Uuid,
    },
    PreviewPrepared {
        asset: Uuid,
    },
    TimelineEdited {
        revision: u64,
        summary: String,
    },
    Exported {
        paths: Vec<String>,
    },
    ScriptWritten {
        voice: VoiceScriptDto,
    },
    VoiceAttached {
        revision: u64,
        without_captions: Option<ServiceError>,
    },
    MulticamCreated {
        cameras: usize,
    },
    ExampleAdded {
        id: Uuid,
    },
    PostWritten {
        post: PostDto,
    },
    Stabilised {
        is_too_shaky: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running { progress: f32 },
    Succeeded { outcome: JobOutcome },
    Failed { error: ServiceError },
    Cancelled,
}

impl JobState {
    pub const fn is_final(&self) -> bool {
        matches!(
            self,
            Self::Succeeded { .. } | Self::Failed { .. } | Self::Cancelled
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobStatusDto {
    pub id: JobId,
    pub kind: JobKind,
    pub state: JobState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageDto {
    Spanish,
    #[default]
    English,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetupDto {
    pub language: LanguageDto,
    pub data_folder: String,
    pub speech_model: Option<String>,
    pub ollama_url: String,
    #[serde(default)]
    pub panels: Vec<f32>,
    #[serde(default)]
    pub theme: ThemeDto,
    #[serde(default)]
    pub shortcuts: BTreeMap<String, String>,
    #[serde(default = "enabled")]
    pub announce_versions: bool,
    #[serde(default = "usual_light_copies_gb")]
    pub light_copies_gb: u32,
}

const fn usual_light_copies_gb() -> u32 {
    SetupDto::USUAL_LIGHT_COPIES_GB
}

impl SetupDto {
    pub const USUAL_LIGHT_COPIES_GB: u32 = 20;
    pub const MOST_LIGHT_COPIES_GB: u32 = 10_000;
}

const fn enabled() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeDto {
    #[default]
    Dark,
    Light,
}
