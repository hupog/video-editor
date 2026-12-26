use super::effects::{Movement, Pace};
use super::montage::Tag;
use super::{Drafting, parse, sound, spec, titles};
use crate::effects::curve;
use crate::formats;
use crate::manual::{self, Transcripts};
use contracts::{
    ClipEdge, Curve, FormatDto, KeyframeDto, LookProperty, PlaceMode, ServiceError, ShapeDto,
    ShapeKindDto, TimelineCommandDto, TrackType, TrimStyle,
};
use domain::{
    Animated, Asset, BlendMode, Clip, ClipId, ColorAdjust, Content, EditCommand, KeyScreen, Mask,
    MaskShape, SequenceId, TimeCode, ToolSpec, Track, TrackKind, TrackState,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write;
use std::ops::RangeInclusive;
use uuid::Uuid;

const NEAR_MARKER: TimeCode = TimeCode::from_millis(500);

#[derive(Default)]
pub(crate) struct Library {
    pub(crate) assets: Vec<Asset>,
    pub(crate) transcripts: Transcripts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Following {
    Picture,
    Mask,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Followed {
    pub(crate) scope: Option<SequenceId>,
    pub(crate) clip: ClipId,
    pub(crate) following: Following,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Property {
    PositionX,
    PositionY,
    Scale,
    Rotation,
    Opacity,
    Speed,
    VolumeDb,
    SoundFadeInMs,
    SoundFadeOutMs,
    LowerUnderSpeechDb,
    Exposure,
    Contrast,
    Saturation,
    Temperature,
    Shadows,
    Highlights,
    Vignette,
    Pixelate,
    RemoveGreen,
    RemoveBlue,
    LutStrength,
    ShadowTint,
    MidtoneTint,
    HighlightTint,
    Curve,
    Pan,
    Equalizer,
    Compressor,
    NoiseGate,
    DeEsser,
    Reverb,
    Stabilise,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AdjustClips {
    refs: Vec<String>,
    #[serde(default)]
    pub(super) changes: Vec<Change>,
    #[schemars(description = "Between two moments; smooth if omitted.")]
    #[serde(default)]
    curve: Option<Pace>,
    #[serde(default)]
    pub(super) blend: Option<BlendMode>,
    #[serde(default)]
    pub(super) movement: Option<Movement>,
    #[schemars(description = "Only for punch_in and shake.")]
    #[serde(default)]
    pub(super) movement_at_ms: i64,
    #[schemars(description = "Name of saved effects, instead of its own.")]
    #[serde(default)]
    pub(super) saved_effects: Option<String>,
    #[schemars(description = "Looks, auto, match, curves, one tone; send help first.")]
    #[serde(default)]
    color: Option<String>,
}

impl AdjustClips {
    pub(super) const fn has_only_changes(&self) -> bool {
        self.blend.is_none()
            && self.movement.is_none()
            && self.saved_effects.is_none()
            && self.color.is_none()
    }

    const fn is_empty(&self) -> bool {
        self.refs.is_empty() || self.changes.is_empty() && self.has_only_changes()
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub(super) property: Property,
    #[schemars(
        description = "One number; red, green and blue for a tint; five from dark to light for curve."
    )]
    pub(super) value: Vec<f32>,
    #[schemars(
        description = "Only to animate position, scale, rotation or opacity: time in the clip, one change per moment."
    )]
    #[serde(default)]
    at_ms: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Shape {
    None,
    Rectangle,
    Ellipse,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetMask {
    r#ref: String,
    shape: Shape,
    #[schemars(
        description = "Center x, center y, width, height and soft edge, in percent of the picture."
    )]
    #[serde(default)]
    area: Option<[f32; 5]>,
    #[serde(default)]
    inverted: bool,
    #[serde(default)]
    follow_face: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Action {
    Split,
    SplitAll,
    Duplicate,
    RemoveLeavingGap,
    MoveTo,
    CloseGap,
    Enable,
    Disable,
    Link,
    Unlink,
    FollowFace,
    SetText,
    AddAdjustmentLayer,
    AddRectangle,
    AddEllipse,
    AddLine,
    AddArrow,
    AddLowerThird,
    AddCredits,
    AddCounter,
    AddProgressBar,
    AddMarker,
    RemoveMarker,
    CreateCaptions,
    AddVideoTrack,
    AddAudioTrack,
    FormatVertical,
    FormatSquare,
    FormatHorizontal,
    SplitScenes,
    Freeze,
    Lift,
    Extract,
    CloseAllGaps,
    Group,
    Ungroup,
    Label,
    SetCanvas,
    AddSticker,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Arrange {
    action: Action,
    #[serde(default)]
    refs: Vec<String>,
    #[serde(default)]
    at_ms: Option<i64>,
    #[serde(default)]
    until_ms: Option<i64>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    color: Option<Tag>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetTrack {
    #[schemars(description = "Such as t1.")]
    track: String,
    #[serde(default)]
    volume_db: Option<f32>,
    #[serde(default)]
    muted: Option<bool>,
    #[serde(default)]
    solo: Option<bool>,
    #[serde(default)]
    hidden: Option<bool>,
    #[serde(default)]
    locked: Option<bool>,
    #[serde(default)]
    remove: bool,
}

pub(super) fn tools() -> [ToolSpec; 4] {
    [
        spec::<AdjustClips>(
            "adjust_clips",
            "Changes the look, movement, speed or sound of clips. Ranges: position -100..100, scale 10..400, rotation -180..180, opacity 0..100, speed 10..400, volume_db -40..12, sound fades 0..5000, lower_under_speech_db 0..30, exposure -3..3, contrast and saturation 0..200, temperature -50..50, shadows and highlights -200..200, tints -25..25, curve -50..50, the rest 0..100. Untouched is 0, or 100 for scale, opacity, speed, contrast and saturation. Sound effects, also for tracks (t1), off if empty: pan -100..100; equalizer low cut, high cut, then Hz, dB, sharpness of up to 3 bands (phone 300, 3400; clear voice 90, 20000, 3000, 3, 1); compressor threshold dB, ratio, makeup dB (-20, 3, 4); noise_gate dB (-45); de_esser dB (8); reverb percent, seconds (20, 1.2).",
        ),
        spec::<SetMask>(
            "set_mask",
            "Shows a clip, or applies an adjustment layer, only inside an area. To hide or brighten a face, add an adjustment layer over it, change its pixelate or exposure and mask that layer with follow_face.",
        ),
        spec::<Arrange>(
            "arrange",
            "Does one editing action. An adjustment layer, whose colors change everything below, and a shape go from at_ms to until_ms. move_to works on the other clips (x1, x2) and until_ms sets their new end. The text of a lower third is name and role in two lines; of a counter, 5 1; of set_canvas, 1920x804@23.976. freeze holds the picture from at_ms to until_ms; lift and extract empty that range and extract closes it. label names and colors clips. add_sticker shows the still asset in text (a2) from at_ms to until_ms.",
        ),
        spec::<SetTrack>("set_track", "Changes or removes a whole track."),
    ]
}

pub(super) fn told(error: ServiceError) -> String {
    match error {
        ServiceError::Invalid { reason } => reason,
        other => other.to_string(),
    }
}

pub(super) fn checked(value: f32, range: &RangeInclusive<f32>) -> Result<f32, String> {
    if range.contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "{value} is outside {} to {}",
            range.start(),
            range.end()
        ))
    }
}

fn many<const N: usize>(values: &[f32], limit: f32) -> Result<[f32; N], String> {
    let values = <[f32; N]>::try_from(values).map_err(|_| format!("send {N} numbers"))?;
    for value in values {
        checked(value, &(-limit..=limit))?;
    }
    Ok(values.map(|value| value / 100.0))
}

pub(super) fn one(values: &[f32], range: RangeInclusive<f32>) -> Result<f32, String> {
    match values {
        [value] => checked(*value, &range),
        _ => Err("send one number".into()),
    }
}

impl Property {
    const fn animated(self) -> Option<(LookProperty, RangeInclusive<f32>, f32)> {
        Some(match self {
            Self::PositionX => (LookProperty::X, -100.0..=100.0, 100.0),
            Self::PositionY => (LookProperty::Y, -100.0..=100.0, 100.0),
            Self::Scale => (LookProperty::Scale, 10.0..=400.0, 100.0),
            Self::Rotation => (LookProperty::Rotation, -180.0..=180.0, 1.0),
            Self::Opacity => (LookProperty::Opacity, 0.0..=100.0, 100.0),
            _ => return None,
        })
    }

    const fn is_heard(self) -> bool {
        matches!(
            self,
            Self::VolumeDb | Self::SoundFadeInMs | Self::SoundFadeOutMs | Self::LowerUnderSpeechDb
        ) || self.is_sound_effect()
    }

    const fn is_sound_effect(self) -> bool {
        matches!(
            self,
            Self::Pan
                | Self::Equalizer
                | Self::Compressor
                | Self::NoiseGate
                | Self::DeEsser
                | Self::Reverb
        )
    }

    fn colored(self, color: &mut ColorAdjust, value: &[f32]) -> Result<(), String> {
        let percent = |range| one(value, range).map(|value| value / 100.0);
        match self {
            Self::Exposure => color.exposure = one(value, -3.0..=3.0)?,
            Self::Contrast => color.contrast = percent(0.0..=200.0)?,
            Self::Saturation => color.saturation = percent(0.0..=200.0)?,
            Self::Temperature => color.temperature = percent(-50.0..=50.0)?,
            Self::Shadows => color.shadows = percent(-200.0..=200.0)?,
            Self::Highlights => color.highlights = percent(-200.0..=200.0)?,
            Self::Vignette => color.vignette = percent(0.0..=100.0)?,
            Self::Pixelate => color.pixelate = percent(0.0..=100.0)?,
            Self::RemoveGreen | Self::RemoveBlue => {
                color.key_strength = percent(0.0..=100.0)?;
                color.key = match self {
                    _ if color.key_strength <= 0.0 => KeyScreen::None,
                    Self::RemoveGreen => KeyScreen::Green,
                    _ => KeyScreen::Blue,
                };
            }
            Self::ShadowTint => color.shadow_tint = many(value, 25.0)?,
            Self::MidtoneTint => color.midtone_tint = many(value, 25.0)?,
            Self::HighlightTint => color.highlight_tint = many(value, 25.0)?,
            Self::Curve => color.curve = many(value, 50.0)?,
            _ => return Err(format!("{self:?} is not a color")),
        }
        Ok(())
    }
}

fn transformed(clip: &Clip, property: LookProperty, value: f32) -> EditCommand {
    let mut transform = clip.transform.clone();
    let part = match property {
        LookProperty::X => &mut transform.x,
        LookProperty::Y => &mut transform.y,
        LookProperty::Scale => &mut transform.scale,
        LookProperty::Rotation => &mut transform.rotation,
        _ => &mut transform.opacity,
    };
    *part = Animated::Fixed(value);
    EditCommand::SetTransform {
        clip: clip.id,
        transform,
    }
}

fn uuid(id: ClipId) -> Uuid {
    *id.as_uuid()
}

impl Drafting {
    pub(crate) fn with_library(mut self, library: Library) -> Self {
        self.library = library;
        self
    }

    pub(crate) fn followed(&self) -> &[Followed] {
        &self.followed
    }

    pub(crate) fn seen_from(&self, scope: Option<SequenceId>) -> domain::Timeline {
        let opened = scope.and_then(|scope| self.project.opened(scope));
        opened.unwrap_or_else(|| self.project.clone())
    }

    pub(super) fn option_call(&mut self, name: &str, input: &Value) -> Result<String, String> {
        let followed = self.followed.len();
        let asked = self.palette.count();
        let done = match name {
            "adjust_clips" => {
                let request = parse(input)?;
                self.atomically(|draft| draft.adjust_clips(&request))
            }
            "set_mask" => {
                let request = parse(input)?;
                self.atomically(|draft| draft.set_mask(&request))
            }
            "arrange" => {
                let request = parse(input)?;
                self.atomically(|draft| draft.arrange(&request))?;
                Ok(format!("{}\n{}", self.status(), self.describe_others()))
            }
            "set_track" => {
                let request = parse(input)?;
                self.atomically(|draft| draft.set_track(&request))?;
                Ok(self.describe_others())
            }
            _ => Err(format!("unknown tool {name}")),
        };
        if done.is_err() {
            self.followed.truncate(followed);
            self.palette.forget_after(asked);
        }
        done
    }

    pub(super) fn request(&mut self, command: TimelineCommandDto) -> Result<(), String> {
        let library = &self.library;
        let commands = manual::commands(
            command,
            &self.timeline,
            &library.assets,
            &library.transcripts,
        )
        .map_err(told)?;
        self.edit(commands)
    }

    pub(super) fn target(&self, name: &str) -> Result<Clip, String> {
        if let Ok(clip) = self.find(name) {
            return Ok(clip);
        }
        name.strip_prefix('x')
            .and_then(|number| number.parse::<usize>().ok())
            .and_then(|number| self.other_refs.get(number.checked_sub(1)?))
            .and_then(|id| self.timeline.clip(*id))
            .map(|(_, clip)| clip.clone())
            .ok_or_else(|| format!("unknown clip ref {name}"))
    }

    fn others(&self) -> impl Iterator<Item = (&Track, &Clip)> {
        let own = self.timeline.track(self.main);
        let links: Vec<_> = own
            .into_iter()
            .flat_map(|track| &track.clips)
            .filter_map(|clip| clip.link)
            .collect();
        self.timeline.clips().filter(move |(track, clip)| {
            track.id != self.main
                && track.kind != TrackKind::Caption
                && clip.link.is_none_or(|link| !links.contains(&link))
        })
    }

    pub(super) fn name_others(&mut self) {
        let new: Vec<_> = self
            .others()
            .map(|(_, clip)| clip.id)
            .filter(|id| !self.other_refs.contains(id))
            .collect();
        self.other_refs.extend(new);
    }

    pub(super) fn describe_others(&self) -> String {
        let mut text = String::from("Tracks:");
        for (track, number) in self.timeline.tracks().iter().zip(1..) {
            let state = &track.state;
            let _ = write!(text, " t{number} {:?} {}", track.kind, track.name);
            for (name, is_on) in [
                ("muted", state.muted),
                ("solo", state.solo),
                ("hidden", state.hidden),
                ("locked", state.locked),
            ] {
                if is_on {
                    let _ = write!(text, " ({name})");
                }
            }
            sound::describe(&mut text, &state.effects);
            text.push(';');
        }
        text.push('\n');
        for (track, clip) in self.others() {
            let position = self.other_refs.iter().position(|id| *id == clip.id);
            let number = position.unwrap_or_default() + 1;
            let content = match &clip.content {
                Content::Title { title } => format!("title {}", title.text),
                Content::Adjustment => "adjustment layer".into(),
                Content::Nested { .. } => "nested clip".into(),
                Content::Asset { asset_id, .. } => self
                    .library
                    .assets
                    .iter()
                    .find(|asset| asset.id == *asset_id)
                    .and_then(|asset| asset.path.file_name())
                    .map_or_else(
                        || "media".into(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
                Content::Shape { shape } => format!("shape {:?}", shape.kind),
                Content::Caption { .. } => continue,
            };
            let _ = writeln!(
                text,
                "x{number}: {content}, on {}, shown at {}-{} ms",
                track.name,
                clip.start.as_millis(),
                clip.end().as_millis()
            );
            text.push_str(&Self::describe_look(clip));
            text.push_str(&sound::describe_clip(clip));
        }
        text
    }

    pub(super) fn sounding(&self, clip: &Clip) -> Result<Clip, String> {
        self.timeline
            .clips()
            .filter(|(track, _)| track.kind == TrackKind::Audio)
            .map(|(_, other)| other)
            .find(|other| other.id == clip.id || other.link.is_some() && other.link == clip.link)
            .cloned()
            .ok_or_else(|| "that clip has no sound".into())
    }

    fn adjust_clips(&mut self, request: &AdjustClips) -> Result<(), String> {
        if request.is_empty() {
            return Err("send refs and changes".into());
        }
        for name in &request.refs {
            if let Some(track) = self.numbered_track(name).map(|track| track.id) {
                self.adjust_track(track, request)
                    .map_err(|error| format!("{name}: {error}"))?;
                continue;
            }
            for change in &request.changes {
                let clip = self.target(name)?;
                self.adjust(&clip, change, request.curve)
                    .map_err(|error| format!("{name} {:?}: {error}", change.property))?;
            }
            self.dress(name, request)?;
            if let Some(color) = &request.color {
                self.recolor(name, color)?;
            }
        }
        Ok(())
    }

    fn adjust(&mut self, clip: &Clip, change: &Change, pace: Option<Pace>) -> Result<(), String> {
        let Change {
            property,
            value,
            at_ms,
        } = change;
        if let Some((look, range, unit)) = property.animated() {
            let value = one(value, range)? / unit;
            return match at_ms {
                Some(at) => self.request(TimelineCommandDto::SetKeyframe {
                    clip: uuid(clip.id),
                    keyframe: KeyframeDto {
                        property: look,
                        at_ticks: TimeCode::from_millis(*at).ticks(),
                        value,
                        curve: pace.map_or(Curve::Smooth, |pace| curve(pace.easing())),
                    },
                }),
                None => self.edit(vec![transformed(clip, look, value)]),
            };
        }
        if at_ms.is_some() {
            return Err("this property cannot be animated".into());
        }
        if *property == Property::Speed {
            return self.request(TimelineCommandDto::SetSpeed {
                clip: uuid(clip.id),
                percent: one(value, 10.0..=400.0)?,
            });
        }
        let command = if *property == Property::Stabilise {
            let strength = one(value, 0.0..=100.0)? / 100.0;
            EditCommand::Stabilise {
                clip: clip.id,
                strength: (strength > 0.0).then_some(strength),
                path: None,
            }
        } else if property.is_heard() {
            let clip = self.sounding(clip)?;
            heard(&clip, *property, value)?
        } else if *property == Property::LutStrength {
            let mut lut = clip.lut.clone().ok_or("this clip has no LUT")?;
            lut.strength = one(value, 0.0..=100.0)? / 100.0;
            EditCommand::SetLut {
                clip: clip.id,
                lut: Some(lut),
            }
        } else {
            let mut color = clip.color;
            property.colored(&mut color, value)?;
            EditCommand::SetColor {
                clip: clip.id,
                color,
            }
        };
        self.edit(vec![command])
    }

    fn set_mask(&mut self, request: &SetMask) -> Result<(), String> {
        let clip = self.target(&request.r#ref)?;
        let shape = match request.shape {
            Shape::None if request.follow_face => {
                return Err("choose ellipse or rectangle to follow a face".into());
            }
            Shape::None => {
                return self.edit(vec![EditCommand::SetMask {
                    clip: clip.id,
                    mask: None,
                }]);
            }
            Shape::Rectangle => MaskShape::Rectangle,
            Shape::Ellipse => MaskShape::Ellipse,
        };
        let [x, y, width, height, feather] = request
            .area
            .unwrap_or([50.0, 50.0, 60.0, 60.0, 10.0])
            .map(|percent| percent / 100.0);
        let mask = Mask {
            shape,
            x: Animated::Fixed(checked(x, &Mask::PLACES)?),
            y: Animated::Fixed(checked(y, &Mask::PLACES)?),
            width: Animated::Fixed(checked(width, &Mask::SIZES)?),
            height: Animated::Fixed(checked(height, &Mask::SIZES)?),
            feather: checked(feather, &(0.0..=1.0))?,
            inverted: request.inverted,
            follows: false,
        };
        self.edit(vec![EditCommand::SetMask {
            clip: clip.id,
            mask: Some(mask),
        }])?;
        if request.follow_face {
            self.follow(&clip, Following::Mask)?;
        }
        Ok(())
    }

    fn follow(&mut self, clip: &Clip, following: Following) -> Result<(), String> {
        let is_allowed = match clip.content {
            Content::Asset { .. } => self
                .timeline
                .clip(clip.id)
                .is_some_and(|(track, _)| track.kind == TrackKind::Video),
            Content::Adjustment => following == Following::Mask,
            _ => false,
        };
        if !is_allowed {
            return Err("only video clips and masks of adjustment layers can follow a face".into());
        }
        if self.is_protected(clip.id) {
            return Err("that clip is protected in this change".into());
        }
        self.followed.push(Followed {
            scope: self.scope,
            clip: clip.id,
            following,
        });
        Ok(())
    }

    fn arrange(&mut self, request: &Arrange) -> Result<(), String> {
        let clips = request
            .refs
            .iter()
            .map(|name| self.target(name))
            .collect::<Result<Vec<_>, _>>()?;
        let at = || {
            let at = request.at_ms.map(TimeCode::from_millis);
            at.map(|at| self.timeline.canvas().frame_rate.snap(at))
                .ok_or("at_ms is missing")
        };
        let command = match request.action {
            Action::SplitAll => TimelineCommandDto::SplitAll {
                at_ticks: at()?.ticks(),
            },
            Action::CloseGap => TimelineCommandDto::CloseGap {
                track: *self.main.as_uuid(),
                at_ticks: at()?.ticks(),
            },
            Action::AddMarker => {
                let text = request.text.as_deref().unwrap_or_default();
                let note = request.note.as_deref().unwrap_or_default();
                return self.mark(at()?, text, note, request.color);
            }
            Action::Lift | Action::Extract => {
                return self.edit(vec![EditCommand::ClearRange {
                    start: at()?,
                    end: self.until(request)?,
                    ripple: request.action == Action::Extract,
                }]);
            }
            Action::CloseAllGaps => {
                return self.edit(vec![EditCommand::CloseGaps { track: None }]);
            }
            Action::RemoveMarker => return self.remove_marker(at()?),
            Action::AddAdjustmentLayer => TimelineCommandDto::PlaceAdjustment {
                at_ticks: at()?.ticks(),
                duration_ticks: (self.until(request)? - at()?).ticks(),
            },
            Action::AddSticker => TimelineCommandDto::PlaceSticker {
                asset: self.picture(request.text.as_deref().unwrap_or_default())?,
                at_ticks: at()?.ticks(),
                duration_ticks: (self.until(request)? - at()?).ticks(),
            },
            Action::AddRectangle | Action::AddEllipse | Action::AddLine | Action::AddArrow => {
                let shape = ShapeDto::new(match request.action {
                    Action::AddEllipse => ShapeKindDto::Ellipse,
                    Action::AddLine => ShapeKindDto::Line,
                    Action::AddArrow => ShapeKindDto::Arrow,
                    _ => ShapeKindDto::Rectangle,
                });
                TimelineCommandDto::PlaceShape {
                    shape,
                    at_ticks: at()?.ticks(),
                    duration_ticks: (self.until(request)? - at()?).ticks(),
                }
            }
            Action::AddLowerThird
            | Action::AddCredits
            | Action::AddCounter
            | Action::AddProgressBar => TimelineCommandDto::PlaceGraphic {
                graphic: titles::ready(request.action, request.text.as_deref().unwrap_or(""))?,
                at_ticks: match request.action {
                    Action::AddCredits => self.main_end().ticks(),
                    Action::AddProgressBar => 0,
                    _ => at()?.ticks(),
                },
            },
            Action::CreateCaptions => TimelineCommandDto::CreateCaptions,
            Action::AddVideoTrack => TimelineCommandDto::AddTrack {
                kind: TrackType::Video,
            },
            Action::AddAudioTrack => TimelineCommandDto::AddTrack {
                kind: TrackType::Audio,
            },
            Action::FormatVertical => return self.set_format(FormatDto::Vertical),
            Action::FormatSquare => return self.set_format(FormatDto::Square),
            Action::FormatHorizontal => return self.set_format(FormatDto::Horizontal),
            Action::SetCanvas => return self.set_canvas(request),
            _ if clips.is_empty() => return Err("refs are missing".into()),
            _ => return self.arrange_clips(request, &clips),
        };
        self.request(command)
    }

    fn picture(&self, name: &str) -> Result<Uuid, String> {
        let (asset, _) = self.source(name.trim())?;
        Ok(*asset.as_uuid())
    }

    fn until(&self, request: &Arrange) -> Result<TimeCode, String> {
        let until = request.until_ms.ok_or("until_ms is missing")?;
        let rate = self.timeline.canvas().frame_rate;
        Ok(rate.snap(TimeCode::from_millis(until)))
    }

    fn arrange_clips(&mut self, request: &Arrange, clips: &[Clip]) -> Result<(), String> {
        let ids: Vec<_> = clips.iter().map(|clip| uuid(clip.id)).collect();
        let command = match request.action {
            Action::Enable | Action::Disable => TimelineCommandDto::SetDisabled {
                clips: self.with_partners(clips),
                disabled: request.action == Action::Disable,
            },
            Action::Link => TimelineCommandDto::Link { clips: ids },
            Action::Unlink => TimelineCommandDto::Unlink {
                clips: self.with_partners(clips),
            },
            Action::RemoveLeavingGap => TimelineCommandDto::RemoveClips {
                clips: ids,
                ripple: false,
            },
            Action::Split => {
                let at = request.at_ms.ok_or("at_ms is missing")?;
                let rate = self.timeline.canvas().frame_rate;
                for clip in ids {
                    self.request(TimelineCommandDto::Split {
                        clip,
                        at_ticks: rate.snap(TimeCode::from_millis(at)).ticks(),
                    })?;
                }
                self.name_new_clips();
                return Ok(());
            }
            Action::SplitScenes
            | Action::Freeze
            | Action::Group
            | Action::Ungroup
            | Action::Label => return self.arrange_montage(request, clips),
            Action::Duplicate => return self.duplicate(clips),
            Action::MoveTo => return self.move_other(request, clips),
            Action::SetText => {
                let text = request.text.clone().ok_or("text is missing")?;
                for clip in ids {
                    let text = text.clone();
                    self.request(TimelineCommandDto::SetText { clip, text })?;
                }
                return Ok(());
            }
            Action::FollowFace => {
                for clip in clips {
                    self.follow(clip, Following::Picture)?;
                }
                return Ok(());
            }
            other => return Err(format!("{other:?} does not work on clips")),
        };
        self.request(command)
    }

    fn arrange_montage(&mut self, request: &Arrange, clips: &[Clip]) -> Result<(), String> {
        match request.action {
            Action::Group => self.group(clips, true),
            Action::Ungroup => self.group(clips, false),
            Action::Freeze => {
                let [clip] = clips else {
                    return Err("freeze one clip at a time".into());
                };
                let at = request.at_ms.ok_or("at_ms is missing")?;
                let at = self.moment(at);
                self.freeze(clip, at, self.until(request)?)?;
                self.name_new_clips();
                Ok(())
            }
            Action::SplitScenes => {
                for clip in clips {
                    self.split_scenes(clip)?;
                }
                self.name_new_clips();
                Ok(())
            }
            _ => {
                for clip in clips {
                    self.label(clip, request.text.as_deref(), request.color)?;
                }
                Ok(())
            }
        }
    }

    fn with_partners(&self, clips: &[Clip]) -> Vec<Uuid> {
        self.timeline
            .clips()
            .map(|(_, clip)| clip)
            .filter(|clip| {
                clips.iter().any(|chosen| {
                    chosen.id == clip.id || clip.link.is_some() && clip.link == chosen.link
                })
            })
            .map(|clip| uuid(clip.id))
            .collect()
    }

    fn duplicate(&mut self, clips: &[Clip]) -> Result<(), String> {
        let mut copied = Vec::new();
        for clip in clips {
            let is_main = self.name_of(clip.id) != "?";
            if is_main {
                let block = self.block(clip);
                copied.extend(block.into_iter().map(|(_, clip)| uuid(clip.id)));
            } else {
                copied.push(uuid(clip.id));
            }
        }
        let end = clips.iter().map(Clip::end).max().unwrap_or(TimeCode::ZERO);
        let content = manual::copy(&self.timeline, &copied).map_err(told)?;
        self.request(TimelineCommandDto::PasteClips {
            content,
            at_ticks: end.ticks(),
            mode: PlaceMode::Insert,
        })?;
        self.name_new_clips();
        Ok(())
    }

    fn move_other(&mut self, request: &Arrange, clips: &[Clip]) -> Result<(), String> {
        let [clip] = clips else {
            return Err("move one clip at a time".into());
        };
        if self.name_of(clip.id) != "?" {
            return Err("use move_clip and trim_clip for the clips of the main track".into());
        }
        let rate = self.timeline.canvas().frame_rate;
        if let Some(at) = request.at_ms {
            let delta = rate.snap(TimeCode::from_millis(at)) - clip.start;
            self.request(TimelineCommandDto::Move {
                clips: vec![uuid(clip.id)],
                delta_ticks: delta.ticks(),
                track: None,
                mode: PlaceMode::Overwrite,
            })?;
        }
        if request.until_ms.is_some() {
            let end = self.until(request)?;
            let (_, moved) = self.timeline.clip(clip.id).ok_or("the clip is gone")?;
            let delta = end - moved.end();
            if delta != TimeCode::ZERO {
                return self.request(TimelineCommandDto::Trim {
                    clip: uuid(clip.id),
                    edge: ClipEdge::End,
                    delta_ticks: delta.ticks(),
                    style: TrimStyle::Normal,
                });
            }
        }
        Ok(())
    }

    fn remove_marker(&mut self, at: TimeCode) -> Result<(), String> {
        let distance = |marker: &&domain::Marker| (marker.at - at).ticks().abs();
        let nearest = self.timeline.markers().iter().min_by_key(distance);
        let marker = nearest
            .filter(|marker| distance(marker) <= NEAR_MARKER.ticks())
            .ok_or("there is no marker at that time")?;
        self.edit(vec![EditCommand::RemoveMarker { id: marker.id }])
    }

    fn set_format(&mut self, format: FormatDto) -> Result<(), String> {
        let commands = manual::change_format(&self.project, &self.library.assets, format);
        self.edit_project(commands)
    }

    fn set_canvas(&mut self, request: &Arrange) -> Result<(), String> {
        let asked = request.text.as_deref().unwrap_or_default();
        let canvas = formats::asked_canvas(asked, *self.project.canvas())?;
        let commands = manual::change_canvas(&self.project, &self.library.assets, canvas);
        self.edit_project(commands)
    }

    fn set_track(&mut self, request: &SetTrack) -> Result<(), String> {
        let track = self
            .numbered_track(&request.track)
            .ok_or_else(|| format!("unknown track {}", request.track))?;
        if request.remove {
            if track.id == self.main {
                return Err("the main track cannot be removed".into());
            }
            return self.edit(vec![EditCommand::RemoveTrack { id: track.id }]);
        }
        let old = track.state;
        let gain_db = match request.volume_db {
            Some(volume) => checked(volume, &(-40.0..=12.0))?,
            None => old.gain_db,
        };
        let state = TrackState {
            locked: request.locked.unwrap_or(old.locked),
            muted: request.muted.unwrap_or(old.muted),
            solo: request.solo.unwrap_or(old.solo),
            hidden: request.hidden.unwrap_or(old.hidden),
            gain_db,
            effects: old.effects,
        };
        self.edit(vec![EditCommand::SetTrackState {
            id: track.id,
            state,
        }])
    }
}

fn heard(clip: &Clip, property: Property, value: &[f32]) -> Result<EditCommand, String> {
    let mut sound = clip.sound.clone();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the range is checked before the conversion"
    )]
    let millis = || one(value, 0.0..=5000.0).map(|value| TimeCode::from_millis(value as i64));
    match property {
        Property::VolumeDb => sound.gain_db = Animated::Fixed(one(value, -40.0..=12.0)?),
        Property::SoundFadeInMs => sound.fade_in = millis()?,
        Property::SoundFadeOutMs => sound.fade_out = millis()?,
        Property::LowerUnderSpeechDb => sound.duck_db = one(value, 0.0..=30.0)?,
        _ => sound::shaped(&mut sound.effects, property, value)?,
    }
    Ok(EditCommand::SetSound {
        clip: clip.id,
        sound,
    })
}
