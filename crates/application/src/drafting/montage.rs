use super::{Drafting, parse, spec};
use crate::manual::{Transcripts, copy};
use crate::montage;
use contracts::{AttributeGroup, MontageDto, TintDto};
use domain::{
    Clip, Content, Direction, Easing, EditCommand, Marker, MarkerId, Pace, RatePoint, Speed,
    TimeCode, ToolSpec,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SplitClip {
    r#ref: String,
    #[schemars(description = "Moment of the edit in milliseconds, inside the clip.")]
    at_ms: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OneClip {
    r#ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FreezeFrame {
    r#ref: String,
    #[schemars(description = "Moment of the edit in milliseconds, inside the clip.")]
    at_ms: i64,
    #[schemars(description = "How long the still picture lasts. From 100 to 60000.")]
    duration_ms: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetPlayback {
    r#ref: String,
    #[schemars(description = "100 is the normal speed. From 10 to 1000. Omit to keep it.")]
    #[serde(default)]
    speed_percent: Option<u16>,
    #[schemars(description = "Length the clip must last, instead of a speed.")]
    #[serde(default)]
    duration_ms: Option<i64>,
    #[schemars(description = "True plays picture and sound backwards.")]
    #[serde(default)]
    backwards: Option<bool>,
    #[schemars(description = "True keeps the pitch of the voice when the speed changes.")]
    #[serde(default)]
    keep_pitch: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SpeedPoint {
    #[schemars(description = "Moment of the edit in milliseconds, inside the clip.")]
    at_ms: i64,
    #[schemars(description = "Speed at that moment. From 10 to 1000.")]
    percent: u16,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetSpeedRamp {
    r#ref: String,
    #[schemars(
        description = "The speed changes smoothly from each point to the next. An empty list removes the ramp."
    )]
    points: Vec<SpeedPoint>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReplaceMedia {
    r#ref: String,
    asset_ref: String,
    source_in_ms: i64,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Settings {
    Picture,
    Color,
    Mask,
    Sound,
    Speed,
    Transition,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CopySettings {
    #[schemars(
        description = "Clip whose settings are copied. An empty string puts the settings back to normal."
    )]
    from_ref: String,
    to_refs: Vec<String>,
    settings: Vec<Settings>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ClearRange {
    from_ms: i64,
    to_ms: i64,
    #[schemars(description = "True joins what is left; false leaves the place empty.")]
    close_gap: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CloseGaps {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GroupClips {
    refs: Vec<String>,
    #[schemars(description = "True makes them move together; false separates them.")]
    together: bool,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Tag {
    None,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct LabelClip {
    r#ref: String,
    name: String,
    color: Tag,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddMarker {
    #[schemars(description = "Moment of the edit in milliseconds.")]
    at_ms: i64,
    name: String,
    note: String,
    color: Tag,
}

pub(super) fn tools() -> Vec<ToolSpec> {
    vec![
        spec::<SplitClip>("split_clip", "Cuts a clip in two at a moment of the edit."),
        spec::<OneClip>(
            "split_scenes",
            "Cuts a clip at every change of shot found in its recording.",
        ),
        spec::<FreezeFrame>(
            "freeze_frame",
            "Holds the picture of a clip still at one moment. What comes later moves.",
        ),
        spec::<SetPlayback>(
            "set_playback",
            "Changes the speed or the length of a clip, plays it backwards or keeps its pitch.",
        ),
        spec::<SetSpeedRamp>(
            "set_speed_ramp",
            "Makes the speed of a clip change along it, for example to slow down the key moment.",
        ),
        spec::<ReplaceMedia>(
            "replace_media",
            "Shows other media in a clip and keeps its place, length and settings.",
        ),
        spec::<CopySettings>(
            "copy_settings",
            "Copies the chosen settings of a clip to others, or puts them back to normal.",
        ),
        spec::<ClearRange>(
            "clear_range",
            "Removes everything between two moments of the edit, on every unlocked track.",
        ),
        spec::<CloseGaps>("close_gaps", "Closes every empty gap of the edit."),
        spec::<GroupClips>("group_clips", "Joins clips so that they move together."),
        spec::<LabelClip>(
            "label_clip",
            "Gives a clip a name and a color in the timeline.",
        ),
        spec::<AddMarker>(
            "add_marker",
            "Leaves a marker with a name, a color and a note.",
        ),
    ]
}

const fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

const fn group_of(settings: Settings) -> AttributeGroup {
    match settings {
        Settings::Picture => AttributeGroup::Picture,
        Settings::Color => AttributeGroup::Color,
        Settings::Mask => AttributeGroup::Mask,
        Settings::Sound => AttributeGroup::Sound,
        Settings::Speed => AttributeGroup::Speed,
        Settings::Transition => AttributeGroup::Transition,
    }
}

const fn tint_of(tag: Tag) -> Option<TintDto> {
    match tag {
        Tag::None => None,
        Tag::Red => Some(TintDto::Red),
        Tag::Orange => Some(TintDto::Orange),
        Tag::Yellow => Some(TintDto::Yellow),
        Tag::Green => Some(TintDto::Green),
        Tag::Teal => Some(TintDto::Teal),
        Tag::Blue => Some(TintDto::Blue),
        Tag::Purple => Some(TintDto::Purple),
        Tag::Pink => Some(TintDto::Pink),
    }
}

pub(super) fn notes(clip: &Clip) -> String {
    let mut text = String::new();
    if let Some(speed) = clip.speed().filter(|_| !clip.is_plain()) {
        match clip.pace.direction {
            Direction::Still => text.push_str(", still picture"),
            Direction::Forward | Direction::Backward => {
                let percent = f64::from(speed.num()) * 100.0 / f64::from(speed.den());
                let _ = write!(text, ", speed {percent:.0} %");
            }
        }
        if clip.pace.direction == Direction::Backward {
            text.push_str(" backwards");
        }
        for point in clip.rate_points() {
            let at = (clip.start + point.at).as_millis();
            let _ = write!(text, ", ramp {:.0} % at {at} ms", point.rate * 100.0);
        }
    }
    if let Some(name) = &clip.name {
        let _ = write!(text, ", named {name}");
    }
    text
}

impl Drafting {
    pub(super) fn call_montage(&mut self, name: &str, input: &Value) -> Result<String, String> {
        match name {
            "split_clip" => {
                let request: SplitClip = parse(input)?;
                let clip = self.find(&request.r#ref)?.id;
                let at = self.moment(request.at_ms);
                self.edit(vec![EditCommand::Split { clip, at }])?;
            }
            "split_scenes" => self.split_scenes(&parse(input)?)?,
            "freeze_frame" => {
                let request: FreezeFrame = parse(input)?;
                if !(100..=60_000).contains(&request.duration_ms) {
                    return Err("a still picture lasts from 100 to 60000 ms".into());
                }
                let command = EditCommand::Freeze {
                    clip: self.find(&request.r#ref)?.id,
                    at: self.moment(request.at_ms),
                    duration: self.moment(request.duration_ms),
                };
                self.edit(vec![command])?;
            }
            "set_playback" => {
                let request = parse(input)?;
                self.atomically(|draft| draft.set_playback(&request))?;
            }
            "set_speed_ramp" => self.set_speed_ramp(&parse(input)?)?,
            "replace_media" => self.replace_media(&parse(input)?)?,
            "copy_settings" => self.copy_settings(&parse(input)?)?,
            "clear_range" => {
                let request: ClearRange = parse(input)?;
                self.edit(vec![EditCommand::ClearRange {
                    start: self.moment(request.from_ms),
                    end: self.moment(request.to_ms),
                    ripple: request.close_gap,
                }])?;
            }
            "close_gaps" => {
                let CloseGaps {} = parse(input)?;
                self.edit(vec![EditCommand::CloseGaps { track: None }])?;
            }
            _ => return self.call_labels(name, input),
        }
        self.name_new_clips();
        Ok(format!("{}\n{}", self.status(), self.describe_timeline()))
    }

    fn call_labels(&mut self, name: &str, input: &Value) -> Result<String, String> {
        let commands = match name {
            "group_clips" => {
                let request: GroupClips = parse(input)?;
                let clips = self.uuids(&request.refs)?;
                let edit = if request.together {
                    MontageDto::Group { clips }
                } else {
                    MontageDto::Ungroup { clips }
                };
                self.planned(edit)?
            }
            "label_clip" => {
                let request: LabelClip = parse(input)?;
                let clip = *self.find(&request.r#ref)?.id.as_uuid();
                let tint = tint_of(request.color);
                let mut commands = self.planned(MontageDto::Rename {
                    clip,
                    name: request.name,
                })?;
                commands.extend(self.planned(MontageDto::Tint {
                    clips: vec![clip],
                    tint,
                })?);
                commands
            }
            "add_marker" => {
                let request: AddMarker = parse(input)?;
                let id = MarkerId::generate();
                let at = self.moment(request.at_ms).max(TimeCode::ZERO);
                let mut commands = vec![EditCommand::AddMarker {
                    marker: Marker {
                        id,
                        at,
                        label: String::new(),
                        note: String::new(),
                        tint: None,
                    },
                }];
                commands.extend(self.planned(MontageDto::SetMarker {
                    marker: *id.as_uuid(),
                    at_ticks: at.ticks(),
                    label: request.name,
                    note: request.note,
                    tint: tint_of(request.color),
                })?);
                commands
            }
            _ => return Err(format!("unknown tool {name}")),
        };
        self.edit(commands)?;
        Ok("ok".into())
    }

    fn planned(&self, edit: MontageDto) -> Result<Vec<EditCommand>, String> {
        montage::commands(edit, &self.timeline, &[], &Transcripts::new())
            .map_err(|error| error.to_string())
    }

    fn moment(&self, millis: i64) -> TimeCode {
        self.timeline.canvas().frame_rate.snap(ms(millis))
    }

    fn uuids(&self, refs: &[String]) -> Result<Vec<uuid::Uuid>, String> {
        refs.iter()
            .map(|name| self.find(name).map(|clip| *clip.id.as_uuid()))
            .collect()
    }

    fn split_scenes(&mut self, request: &OneClip) -> Result<(), String> {
        let clip = self.find(&request.r#ref)?;
        let Content::Asset { asset_id, .. } = &clip.content else {
            return Err("only media clips have scenes".into());
        };
        let analysis = self
            .sources
            .values()
            .find(|(id, _)| id == asset_id)
            .and_then(|(_, source)| source.analysis.as_ref())
            .ok_or("this media is not analyzed")?;
        let frame = self.timeline.canvas().frame_rate.frame_duration();
        let commands = montage::scene_cuts(&clip, &analysis.scene_cuts, frame);
        if commands.is_empty() {
            return Err("this clip has no change of shot".into());
        }
        self.edit(commands)
    }

    fn set_playback(&mut self, request: &SetPlayback) -> Result<(), String> {
        let explained = |error: contracts::ServiceError| error.to_string();
        if let Some(backwards) = request.backwards {
            let clip = self.find(&request.r#ref)?;
            let command = montage::backward_command(&clip, backwards).map_err(explained)?;
            self.edit(vec![command])?;
        }
        if let Some(percent) = request.speed_percent {
            if !(10..=1000).contains(&percent) {
                return Err("the speed goes from 10 to 1000".into());
            }
            let clip = self.find(&request.r#ref)?.id;
            let speed = Speed::new(u32::from(percent), 100).map_err(|error| error.to_string())?;
            self.edit(vec![EditCommand::SetSpeed {
                clip,
                speed,
                ripple: true,
            }])?;
        }
        if let Some(duration) = request.duration_ms {
            let clip = self.find(&request.r#ref)?;
            let command = montage::fit(&clip, self.moment(duration)).map_err(explained)?;
            self.edit(vec![command])?;
        }
        if let Some(keep) = request.keep_pitch {
            let clip = self.find(&request.r#ref)?;
            let pace = Pace {
                keep_pitch: keep,
                ..clip.pace.clone()
            };
            let speed = clip.speed().ok_or("this clip has no speed")?;
            self.edit(vec![EditCommand::SetPace {
                clip: clip.id,
                speed,
                pace,
                ripple: true,
            }])?;
        }
        Ok(())
    }

    fn set_speed_ramp(&mut self, request: &SetSpeedRamp) -> Result<(), String> {
        let clip = self.find(&request.r#ref)?;
        let points: Vec<_> = request
            .points
            .iter()
            .map(|point| RatePoint {
                at: ms(point.at_ms) - clip.start,
                rate: f32::from(point.percent) / 100.0,
                easing: Easing::Smooth,
            })
            .collect();
        let is_inside = |point: &RatePoint| (TimeCode::ZERO..=clip.duration).contains(&point.at);
        if !points.iter().all(is_inside) {
            return Err("every point must be inside the clip".into());
        }
        let command = montage::ramp(&clip, &points).map_err(|error| error.to_string())?;
        self.edit(vec![command])
    }

    fn replace_media(&mut self, request: &ReplaceMedia) -> Result<(), String> {
        let clip = self.find(&request.r#ref)?;
        let (asset, source) = self.source(&request.asset_ref)?;
        let facts = *self.catalog.get(asset).ok_or("unknown media")?;
        let spoken = source.analysis.iter();
        let transcripts: Transcripts = spoken
            .map(|analysis| (*asset, analysis.transcript.clone()))
            .collect();
        let start = self.moment(request.source_in_ms);
        let commands =
            montage::replace(&self.timeline, &clip, (*asset, facts), start, &transcripts)
                .map_err(|error| error.to_string())?;
        self.edit(commands)
    }

    fn copy_settings(&mut self, request: &CopySettings) -> Result<(), String> {
        let clips = self.uuids(&request.to_refs)?;
        let groups = request.settings.iter().map(|own| group_of(*own)).collect();
        let edit = if request.from_ref.is_empty() {
            MontageDto::ClearAttributes { clips, groups }
        } else {
            let from = *self.find(&request.from_ref)?.id.as_uuid();
            let content = copy(&self.timeline, &[from]).map_err(|error| error.to_string())?;
            MontageDto::PasteAttributes {
                content,
                clips,
                groups,
            }
        };
        let commands = self.planned(edit)?;
        self.edit(commands)
    }
}
