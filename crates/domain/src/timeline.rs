use crate::animated::{Animated, Easing};
use crate::brand::{BrandFile, BrandFileKind, BrandPart};
use crate::color::{CameraLog, ColorStep, are_valid_steps};
use crate::effects::{BlendMode, Effect, is_valid_stack};
use crate::graphics::{Graphic, Shape, TextAlign, TextBox, TextShadow};
use crate::ids::{AssetId, ClipId, GroupId, LinkId, MarkerId, SequenceId, StyleId, TrackId};
use crate::nesting::{MAX_DEPTH, check_nesting};
use crate::pace::{Direction, Pace};
use crate::sound::SoundEffects;
use crate::steady::{CameraPath, Steady};
use crate::time::{FrameRate, Speed, TimeCode, TimeRange};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::Arc;
use thiserror::Error;

const MAX_DUCK_DB: f32 = 60.0;
pub(crate) const LONGEST_EDIT: TimeCode = TimeCode::from_millis(24 * 3600 * 1000);
pub(crate) const SOURCE_TOLERANCE: TimeCode = TimeCode::from_millis(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
}

impl Canvas {
    pub const VERTICAL: Self = Self {
        width: 1080,
        height: 1920,
        frame_rate: FrameRate::FPS_30,
    };

    #[must_use]
    pub const fn with_size(self, width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Audio,
    Caption,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches that users toggle one by one"
)]
pub struct TrackState {
    pub locked: bool,
    pub muted: bool,
    pub solo: bool,
    pub hidden: bool,
    pub gain_db: f32,
    #[serde(skip_serializing_if = "SoundEffects::is_neutral")]
    pub effects: SoundEffects,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Transform {
    pub fit: Fit,
    pub x: Animated,
    pub y: Animated,
    pub scale: Animated,
    pub rotation: Animated,
    pub opacity: Animated,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            fit: Fit::Cover,
            x: Animated::Fixed(0.0),
            y: Animated::Fixed(0.0),
            scale: Animated::Fixed(1.0),
            rotation: Animated::Fixed(0.0),
            opacity: Animated::Fixed(1.0),
        }
    }
}

impl Transform {
    fn properties(&self) -> [&Animated; 5] {
        [&self.x, &self.y, &self.scale, &self.rotation, &self.opacity]
    }

    fn properties_mut(&mut self) -> [&mut Animated; 5] {
        [
            &mut self.x,
            &mut self.y,
            &mut self.scale,
            &mut self.rotation,
            &mut self.opacity,
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KeyScreen {
    #[default]
    None,
    Green,
    Blue,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ColorAdjust {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub shadows: f32,
    pub highlights: f32,
    pub vignette: f32,
    pub pixelate: f32,
    pub key: KeyScreen,
    pub key_strength: f32,
    pub shadow_tint: [f32; 3],
    pub midtone_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
    pub curve: [f32; 5],
}

impl Default for ColorAdjust {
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
            key: KeyScreen::None,
            key_strength: 0.5,
            shadow_tint: [0.0; 3],
            midtone_tint: [0.0; 3],
            highlight_tint: [0.0; 3],
            curve: [0.0; 5],
        }
    }
}

impl ColorAdjust {
    pub fn is_shaped(&self) -> bool {
        self.shaping().any(|value| value != 0.0)
    }

    fn shaping(&self) -> impl Iterator<Item = f32> {
        [self.shadow_tint, self.midtone_tint, self.highlight_tint]
            .into_iter()
            .flatten()
            .chain(self.curve)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MaskShape {
    Rectangle,
    Ellipse,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Mask {
    pub shape: MaskShape,
    pub x: Animated,
    pub y: Animated,
    pub width: Animated,
    pub height: Animated,
    pub feather: f32,
    pub inverted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows: bool,
}

impl Mask {
    pub const PLACES: RangeInclusive<f32> = -1.0..=2.0;
    pub const SIZES: RangeInclusive<f32> = 0.01..=2.0;

    pub(crate) fn is_valid(&self) -> bool {
        [&self.x, &self.y]
            .iter()
            .all(|place| place.stays_within(&Self::PLACES))
            && [&self.width, &self.height]
                .iter()
                .all(|size| size.stays_within(&Self::SIZES))
            && (0.0..=1.0).contains(&self.feather)
    }

    const fn properties_mut(&mut self) -> [&mut Animated; 4] {
        [&mut self.x, &mut self.y, &mut self.width, &mut self.height]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Lut {
    pub path: String,
    pub strength: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sound {
    pub gain_db: Animated,
    pub fade_in: TimeCode,
    pub fade_out: TimeCode,
    #[serde(default)]
    pub duck_db: f32,
    #[serde(default)]
    pub clean_voice: bool,
    #[serde(default, skip_serializing_if = "SoundEffects::is_neutral")]
    pub effects: SoundEffects,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            gain_db: Animated::Fixed(0.0),
            fade_in: TimeCode::ZERO,
            fade_out: TimeCode::ZERO,
            duck_db: 0.0,
            clean_voice: false,
            effects: SoundEffects::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: TimeCode,
    #[serde(default)]
    pub easing: Easing,
}

impl Transition {
    pub const fn new(kind: TransitionKind, duration: TimeCode) -> Self {
        Self {
            kind,
            duration,
            easing: Easing::Linear,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Word {
    pub text: String,
    pub start: TimeCode,
    pub end: TimeCode,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Title {
    pub text: String,
    pub style: StyleId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    Asset {
        asset_id: AssetId,
        source_start: TimeCode,
        speed: Speed,
    },
    Title {
        title: Title,
    },
    Adjustment,
    Caption {
        words: Vec<Word>,
        style: StyleId,
    },
    Nested {
        sequence: SequenceId,
        source_start: TimeCode,
        speed: Speed,
    },
    Shape {
        shape: Shape,
    },
}

impl Content {
    pub(crate) const fn source(&self) -> Option<(TimeCode, Speed)> {
        match self {
            Self::Asset {
                source_start,
                speed,
                ..
            }
            | Self::Nested {
                source_start,
                speed,
                ..
            } => Some((*source_start, *speed)),
            Self::Title { .. } | Self::Adjustment | Self::Caption { .. } | Self::Shape { .. } => {
                None
            }
        }
    }

    pub(crate) const fn source_mut(&mut self) -> Option<(&mut TimeCode, &mut Speed)> {
        match self {
            Self::Asset {
                source_start,
                speed,
                ..
            }
            | Self::Nested {
                source_start,
                speed,
                ..
            } => Some((source_start, speed)),
            Self::Title { .. } | Self::Adjustment | Self::Caption { .. } | Self::Shape { .. } => {
                None
            }
        }
    }

    fn fits(&self, kind: TrackKind) -> bool {
        match self {
            Self::Asset { .. } | Self::Nested { .. } => {
                matches!(kind, TrackKind::Video | TrackKind::Audio)
            }
            Self::Title { .. } | Self::Adjustment | Self::Shape { .. } => kind == TrackKind::Video,
            Self::Caption { .. } => kind == TrackKind::Caption,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Clip {
    pub id: ClipId,
    pub start: TimeCode,
    pub duration: TimeCode,
    pub content: Content,
    #[serde(default)]
    pub link: Option<LinkId>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub color: ColorAdjust,
    #[serde(default)]
    pub lut: Option<Lut>,
    #[serde(default)]
    pub mask: Option<Mask>,
    #[serde(default)]
    pub sound: Sound,
    #[serde(default)]
    pub transition_in: Option<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<BrandPart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub blend: BlendMode,
    #[serde(default)]
    pub pace: Pace,
    #[serde(default)]
    pub group: Option<GroupId>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub tint: Option<Tint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_steps: Vec<ColorStep>,
    #[serde(default, skip_serializing_if = "CameraLog::is_none")]
    pub camera: CameraLog,
    #[serde(default, skip_serializing_if = "Graphic::is_plain")]
    pub graphic: Graphic,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steady: Option<Steady>,
}

impl Clip {
    pub fn new(id: ClipId, start: TimeCode, duration: TimeCode, content: Content) -> Self {
        Self {
            id,
            start,
            duration,
            content,
            link: None,
            disabled: false,
            transform: Transform::default(),
            color: ColorAdjust::default(),
            lut: None,
            mask: None,
            sound: Sound::default(),
            transition_in: None,
            brand: None,
            effects: Vec::new(),
            blend: BlendMode::Normal,
            pace: Pace::default(),
            group: None,
            name: None,
            tint: None,
            color_steps: Vec::new(),
            camera: CameraLog::None,
            graphic: Graphic::default(),
            steady: None,
        }
    }

    pub fn end(&self) -> TimeCode {
        self.start + self.duration
    }

    pub(crate) fn trim_start(&mut self, delta: TimeCode) {
        let played = self.consumed(delta);
        self.start += delta;
        self.duration = self.duration - delta;
        if self.pace.direction == Direction::Forward
            && let Some((source_start, _)) = self.content.source_mut()
        {
            *source_start += played;
        }
        if let Content::Caption { words, .. } = &mut self.content {
            for word in words.iter_mut() {
                word.start = (word.start - delta).max(TimeCode::ZERO);
                word.end = word.end - delta;
            }
            words.retain(|word| word.end > word.start);
        }
        self.pace.shift(-delta);
        for property in self.animated_mut() {
            property.shift(-delta);
        }
    }

    pub(crate) fn animated_mut(&mut self) -> impl Iterator<Item = &mut Animated> {
        let steps = self.color_steps.iter_mut();
        let masks = self
            .mask
            .iter_mut()
            .chain(steps.filter_map(|step| step.mask.as_mut()));
        let masked = masks.flat_map(Mask::properties_mut);
        let look = self.transform.properties_mut().into_iter().chain(masked);
        let effects = self.effects.iter_mut();
        look.chain([&mut self.sound.gain_db])
            .chain(effects.flat_map(|effect| effect.values.values_mut()))
    }

    pub(crate) fn slip(&mut self, delta: TimeCode) -> bool {
        let before = self.clone();
        let Some((source_start, speed)) = self.content.source_mut() else {
            return false;
        };
        *source_start += delta;
        let shown = speed.source_to_timeline(delta);
        let steps = self.color_steps.iter_mut();
        let masks = steps.filter_map(|step| step.mask.as_mut());
        let masks = self.mask.iter_mut().chain(masks);
        for property in masks.flat_map(Mask::properties_mut) {
            if before.pace.is_steady() {
                property.shift(-shown);
            } else {
                property.map_times(|at| before.elapsed_before_slip(at, delta));
            }
        }
        true
    }

    pub(crate) fn trim_end(&mut self, delta: TimeCode) {
        let longer = self.duration + delta;
        if self.pace.direction == Direction::Backward {
            let more = self.consumed(longer) - self.consumed(self.duration);
            if let Some((source_start, _)) = self.content.source_mut() {
                *source_start = *source_start - more;
            }
        }
        self.duration = longer;
        if let Content::Caption { words, .. } = &mut self.content {
            for word in words.iter_mut() {
                word.end = word.end.min(self.duration);
            }
            words.retain(|word| word.end > word.start);
        }
    }

    fn has_valid_values(&self) -> bool {
        let color = &self.color;
        self.transform
            .properties()
            .into_iter()
            .chain([&self.sound.gain_db])
            .all(Animated::is_valid)
            && self.speed().is_none_or(Speed::is_valid)
            && self.pace.is_valid()
            && (0.0..=1.0).contains(&color.pixelate)
            && [
                color.exposure,
                color.contrast,
                color.saturation,
                color.temperature,
                color.shadows,
                color.highlights,
                color.vignette,
                color.key_strength,
            ]
            .into_iter()
            .chain(color.shaping())
            .all(f32::is_finite)
            && self
                .lut
                .as_ref()
                .is_none_or(|lut| (0.0..=1.0).contains(&lut.strength))
            && self.mask.as_ref().is_none_or(Mask::is_valid)
            && (0.0..=MAX_DUCK_DB).contains(&self.sound.duck_db)
            && self.sound.effects.is_valid()
            && !self.sound.fade_in.is_negative()
            && !self.sound.fade_out.is_negative()
            && self.transition_in.is_none_or(|transition| {
                transition.duration > TimeCode::ZERO && transition.easing.is_valid()
            })
            && is_valid_stack(&self.effects)
            && are_valid_steps(&self.color_steps)
            && self.graphic.is_valid()
            && self.steady.is_none_or(Steady::is_valid)
            && !matches!(&self.content, Content::Shape { shape } if !shape.is_valid())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Track {
    pub id: TrackId,
    pub kind: TrackKind,
    pub name: String,
    #[serde(default)]
    pub state: TrackState,
    #[serde(default)]
    pub clips: Vec<Clip>,
}

impl Track {
    pub fn new(id: TrackId, kind: TrackKind, name: impl Into<String>) -> Self {
        Self {
            id,
            kind,
            name: name.into(),
            state: TrackState::default(),
            clips: Vec::new(),
        }
    }

    pub fn end(&self) -> TimeCode {
        self.clips.last().map_or(TimeCode::ZERO, Clip::end)
    }

    pub fn clip_at(&self, at: TimeCode) -> Option<&Clip> {
        let next = self.clips.partition_point(|clip| clip.start <= at);
        self.clips
            .get(next.checked_sub(1)?)
            .filter(|clip| at < clip.end())
    }

    pub(crate) fn sort(&mut self) {
        self.clips.sort_by_key(|clip| (clip.start, clip.id));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tint {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Marker {
    pub id: MarkerId,
    pub at: TimeCode,
    pub label: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub tint: Option<Tint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sequence {
    pub(crate) id: SequenceId,
    pub(crate) tracks: Vec<Track>,
    #[serde(default)]
    pub(crate) markers: Vec<Marker>,
}

impl Sequence {
    pub const fn id(&self) -> SequenceId {
        self.id
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn markers(&self) -> &[Marker] {
        &self.markers
    }

    pub fn duration(&self) -> TimeCode {
        length(&self.tracks)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetFacts {
    pub duration: Option<TimeCode>,
    pub has_video: bool,
    pub has_audio: bool,
}

pub type AssetCatalog = HashMap<AssetId, AssetFacts>;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Violation {
    #[error("track {track} has overlapping clips {first} and {second}")]
    Overlap {
        track: TrackId,
        first: ClipId,
        second: ClipId,
    },
    #[error("clip {0} starts before zero")]
    NegativeStart(ClipId),
    #[error("clip {0} has no duration")]
    EmptyClip(ClipId),
    #[error("clip {0} does not belong in this kind of track")]
    WrongTrackKind(ClipId),
    #[error("clip {0} uses an unknown asset")]
    UnknownAsset(ClipId),
    #[error("clip {0} reads outside its source media")]
    OutsideSource(ClipId),
    #[error("clip {0} ends after 24 hours")]
    TooLong(ClipId),
    #[error("clip {0} has an invalid value")]
    InvalidValue(ClipId),
    #[error("the volume of track {0} has an invalid value")]
    InvalidTrackGain(TrackId),
    #[error("the sound effects of track {0} have an invalid value")]
    InvalidTrackEffects(TrackId),
    #[error("identifier {0} is used more than once")]
    Duplicate(uuid::Uuid),
    #[error("the canvas must have an even, non-zero size of at most 8192 pixels")]
    InvalidCanvas,
    #[error("the text style has an invalid value")]
    InvalidTextStyle,
    #[error("clip {0} opens a nested sequence that does not exist")]
    UnknownSequence(ClipId),
    #[error("a nested sequence contains itself or is more than {MAX_DEPTH} levels deep")]
    NestedTooDeep,
    #[error("the nested sequences have too many clips")]
    NestedTooLarge,
    #[error("the project keeps too much measured camera movement")]
    TooMuchCamera,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct TextStyle {
    pub fill: [u8; 3],
    pub accent: [u8; 3],
    pub size: f32,
    pub caption_height: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<BrandFile>,
    pub outline: [u8; 3],
    pub outline_width: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<TextShadow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<TextBox>,
    pub align: TextAlign,
    pub letter_spacing: f32,
    pub line_spacing: f32,
    pub rest_size: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_letters: Option<u8>,
    pub caption_lines: u8,
}

impl Default for TextStyle {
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
            align: TextAlign::Center,
            letter_spacing: 0.0,
            line_spacing: 1.0,
            rest_size: 1.0,
            line_letters: None,
            caption_lines: 2,
        }
    }
}

impl TextStyle {
    pub(crate) fn is_valid(&self) -> bool {
        let has_font = |font: &BrandFile| font.is_valid(BrandFileKind::Font);
        (0.4..=2.5).contains(&self.size)
            && (0.05..=0.95).contains(&self.caption_height)
            && self.font.as_ref().is_none_or(has_font)
            && (0.0..=0.3).contains(&self.outline_width)
            && self.shadow.as_ref().is_none_or(TextShadow::is_valid)
            && self.background.as_ref().is_none_or(TextBox::is_valid)
            && (-0.1..=1.0).contains(&self.letter_spacing)
            && (0.6..=3.0).contains(&self.line_spacing)
            && (0.2..=2.0).contains(&self.rest_size)
            && self.line_letters.is_none_or(|letters| letters >= 8)
            && (1..=6).contains(&self.caption_lines)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RawTimeline")]
pub struct Timeline {
    pub(crate) id: SequenceId,
    pub(crate) canvas: Canvas,
    pub(crate) tracks: Vec<Track>,
    pub(crate) markers: Vec<Marker>,
    pub(crate) text_style: TextStyle,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) nested: Vec<Sequence>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) unbranded: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) paths: Vec<Arc<CameraPath>>,
}

#[derive(Deserialize, JsonSchema)]
struct RawTimeline {
    id: SequenceId,
    canvas: Canvas,
    tracks: Vec<Track>,
    #[serde(default)]
    markers: Vec<Marker>,
    #[serde(default)]
    text_style: TextStyle,
    #[serde(default)]
    nested: Vec<Sequence>,
    #[serde(default)]
    unbranded: bool,
    #[serde(default)]
    paths: Vec<Arc<CameraPath>>,
}

impl TryFrom<RawTimeline> for Timeline {
    type Error = Violation;

    fn try_from(raw: RawTimeline) -> Result<Self, Violation> {
        let mut timeline = Self {
            id: raw.id,
            canvas: raw.canvas,
            tracks: raw.tracks,
            markers: raw.markers,
            text_style: raw.text_style,
            nested: raw.nested,
            unbranded: raw.unbranded,
            paths: raw.paths,
        };
        timeline.normalize();
        timeline.validate_structure()?;
        Ok(timeline)
    }
}

impl Timeline {
    pub fn new(id: SequenceId, canvas: Canvas) -> Result<Self, Violation> {
        let timeline = Self {
            id,
            canvas,
            tracks: Vec::new(),
            markers: Vec::new(),
            text_style: TextStyle::default(),
            nested: Vec::new(),
            unbranded: false,
            paths: Vec::new(),
        };
        timeline.validate_structure()?;
        Ok(timeline)
    }

    pub const fn id(&self) -> SequenceId {
        self.id
    }

    pub const fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub const fn text_style(&self) -> &TextStyle {
        &self.text_style
    }

    pub const fn is_branded(&self) -> bool {
        !self.unbranded
    }

    #[must_use]
    pub fn with_text_style(self, text_style: TextStyle) -> Self {
        if text_style.is_valid() {
            Self { text_style, ..self }
        } else {
            self
        }
    }

    pub fn markers(&self) -> &[Marker] {
        &self.markers
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.iter().find(|track| track.id == id)
    }

    pub fn clips(&self) -> impl Iterator<Item = (&Track, &Clip)> {
        clips_of(&self.tracks)
    }

    pub fn clip(&self, id: ClipId) -> Option<(&Track, &Clip)> {
        self.clips().find(|(_, clip)| clip.id == id)
    }

    pub fn duration(&self) -> TimeCode {
        length(&self.tracks)
    }

    pub(crate) fn normalize(&mut self) {
        let nested = self.nested.iter_mut();
        let scopes = nested.map(|sequence| (&mut sequence.tracks, &mut sequence.markers));
        for (tracks, markers) in scopes.chain([(&mut self.tracks, &mut self.markers)]) {
            tracks.iter_mut().for_each(Track::sort);
            markers.sort_by_key(|marker| (marker.at, marker.id));
        }
        self.nested.sort_by_key(|sequence| sequence.id);
    }

    pub(crate) fn scopes(&self) -> impl Iterator<Item = &[Track]> {
        let nested = self.nested.iter().map(|sequence| &sequence.tracks[..]);
        std::iter::once(&self.tracks[..]).chain(nested)
    }

    pub fn validate(&self, assets: &AssetCatalog) -> Result<(), Violation> {
        self.validate_structure()?;
        for (track, clip) in self.scopes().flat_map(clips_of) {
            if clip.end() > LONGEST_EDIT {
                return Err(Violation::TooLong(clip.id));
            }
            let Content::Asset { asset_id, .. } = &clip.content else {
                continue;
            };
            let facts = assets
                .get(asset_id)
                .ok_or(Violation::UnknownAsset(clip.id))?;
            let has_media = match track.kind {
                TrackKind::Video => facts.has_video,
                TrackKind::Audio => facts.has_audio,
                TrackKind::Caption => false,
            };
            if !has_media {
                return Err(Violation::WrongTrackKind(clip.id));
            }
            let source = clip.source_range().ok_or(Violation::EmptyClip(clip.id))?;
            let past_the_end = facts
                .duration
                .is_some_and(|duration| source.end() > duration + SOURCE_TOLERANCE);
            if source.start().is_negative() || past_the_end {
                return Err(Violation::OutsideSource(clip.id));
            }
        }
        Ok(())
    }

    fn validate_structure(&self) -> Result<(), Violation> {
        let Canvas { width, height, .. } = self.canvas;
        let valid_side = |side: u32| (2..=8192).contains(&side) && side.is_multiple_of(2);
        if !valid_side(width) || !valid_side(height) {
            return Err(Violation::InvalidCanvas);
        }
        if !self.text_style.is_valid() {
            return Err(Violation::InvalidTextStyle);
        }
        self.scopes().try_for_each(validate_tracks)?;
        self.check_paths()?;
        check_nesting(self)
    }
}

fn clips_of(tracks: &[Track]) -> impl Iterator<Item = (&Track, &Clip)> {
    tracks
        .iter()
        .flat_map(|track| track.clips.iter().map(move |clip| (track, clip)))
}

fn length(tracks: &[Track]) -> TimeCode {
    tracks.iter().map(Track::end).max().unwrap_or_default()
}

pub(crate) fn validate_tracks(tracks: &[Track]) -> Result<(), Violation> {
    let mut seen = HashSet::new();
    for track in tracks {
        if !seen.insert(*track.id.as_uuid()) {
            return Err(Violation::Duplicate(*track.id.as_uuid()));
        }
        if !track.state.gain_db.is_finite() {
            return Err(Violation::InvalidTrackGain(track.id));
        }
        if !track.state.effects.is_valid() {
            return Err(Violation::InvalidTrackEffects(track.id));
        }
        for clip in &track.clips {
            if !seen.insert(*clip.id.as_uuid()) {
                return Err(Violation::Duplicate(*clip.id.as_uuid()));
            }
            validate_clip(track.kind, clip)?;
        }
        for pair in track.clips.windows(2) {
            if pair[1].start < pair[0].end() {
                return Err(Violation::Overlap {
                    track: track.id,
                    first: pair[0].id,
                    second: pair[1].id,
                });
            }
        }
    }
    Ok(())
}

fn validate_clip(kind: TrackKind, clip: &Clip) -> Result<(), Violation> {
    if clip.start.is_negative() {
        return Err(Violation::NegativeStart(clip.id));
    }
    if clip.duration <= TimeCode::ZERO {
        return Err(Violation::EmptyClip(clip.id));
    }
    let is_nested = matches!(clip.content, Content::Nested { .. });
    let is_sensible =
        |range: TimeRange| !range.start().is_negative() && range.end() <= LONGEST_EDIT;
    if is_nested && !clip.source_range().is_some_and(is_sensible) {
        return Err(Violation::OutsideSource(clip.id));
    }
    let is_silent_still = clip.pace.direction == Direction::Still && kind == TrackKind::Audio;
    if !clip.content.fits(kind) || is_silent_still {
        return Err(Violation::WrongTrackKind(clip.id));
    }
    if !clip.has_valid_values() {
        return Err(Violation::InvalidValue(clip.id));
    }
    Ok(())
}
