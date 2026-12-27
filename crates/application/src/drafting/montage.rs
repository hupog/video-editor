use super::{Drafting, parse, spec};
use crate::manual::{Transcripts, copy};
use crate::montage;
use contracts::{AttributeGroup, MontageDto, TintDto};
use domain::{
    Clip, Content, Direction, Easing, EditCommand, Pace, RatePoint, Speed, TimeCode, ToolSpec,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SpeedPoint {
    at_ms: i64,
    percent: u16,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetPlayback {
    r#ref: String,
    #[schemars(description = "From 10 to 1000.")]
    #[serde(default)]
    speed_percent: Option<u16>,
    #[schemars(description = "New length, instead of a speed.")]
    #[serde(default)]
    duration_ms: Option<i64>,
    #[serde(default)]
    backwards: Option<bool>,
    #[serde(default)]
    keep_pitch: Option<bool>,
    #[schemars(
        description = "Speeds at moments of the edit, with smooth changes. Empty removes them."
    )]
    #[serde(default)]
    ramp: Option<Vec<SpeedPoint>>,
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
    Effects,
    Design,
    Steady,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CopySettings {
    #[schemars(description = "Empty puts the settings back to normal.")]
    from_ref: String,
    to_refs: Vec<String>,
    settings: Vec<Settings>,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Tag {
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

pub(super) fn tools() -> [ToolSpec; 3] {
    [
        spec::<SetPlayback>(
            "set_playback",
            "Changes the speed of a clip, plays it backwards or keeps its pitch.",
        ),
        spec::<ReplaceMedia>(
            "replace_media",
            "Shows other media in a clip and keeps the rest.",
        ),
        spec::<CopySettings>("copy_settings", "Copies settings of a clip to others."),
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
        Settings::Effects => AttributeGroup::Effects,
        Settings::Design => AttributeGroup::Design,
        Settings::Steady => AttributeGroup::Steady,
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
            "set_playback" => {
                let request = parse(input)?;
                self.atomically(|draft| draft.set_playback(&request))?;
            }
            "replace_media" => self.replace_media(&parse(input)?)?,
            "copy_settings" => self.copy_settings(&parse(input)?)?,
            _ => return self.option_call(name, input),
        }
        self.name_new_clips();
        Ok(format!("{}\n{}", self.status(), self.describe_timeline()))
    }

    pub(super) fn freeze(
        &mut self,
        clip: &Clip,
        at: TimeCode,
        until: TimeCode,
    ) -> Result<(), String> {
        let duration = until - at;
        if !(ms(100)..=ms(60_000)).contains(&duration) {
            return Err("a still picture lasts from 100 to 60000 ms".into());
        }
        self.edit(vec![EditCommand::Freeze {
            clip: clip.id,
            at,
            duration,
        }])
    }

    pub(super) fn group(&mut self, clips: &[Clip], together: bool) -> Result<(), String> {
        let clips = clips.iter().map(|clip| *clip.id.as_uuid()).collect();
        let commands = self.planned(if together {
            MontageDto::Group { clips }
        } else {
            MontageDto::Ungroup { clips }
        })?;
        self.edit(commands)
    }

    pub(super) fn label(
        &mut self,
        clip: &Clip,
        name: Option<&str>,
        color: Option<Tag>,
    ) -> Result<(), String> {
        let id = *clip.id.as_uuid();
        let mut commands = Vec::new();
        if let Some(name) = name {
            commands.extend(self.planned(MontageDto::Rename {
                clip: id,
                name: name.into(),
            })?);
        }
        if let Some(color) = color {
            commands.extend(self.planned(MontageDto::Tint {
                clips: vec![id],
                tint: tint_of(color),
            })?);
        }
        self.edit(commands)
    }

    pub(super) fn mark(
        &mut self,
        at: TimeCode,
        name: &str,
        note: &str,
        color: Option<Tag>,
    ) -> Result<(), String> {
        let commands = self.planned(MontageDto::Mark {
            at_ticks: at.ticks(),
            label: name.into(),
            note: note.into(),
            tint: color.and_then(tint_of),
        })?;
        self.edit(commands)
    }

    fn planned(&self, edit: MontageDto) -> Result<Vec<EditCommand>, String> {
        montage::commands(edit, &self.timeline, &[], &Transcripts::new())
            .map_err(|error| error.to_string())
    }

    pub(super) fn moment(&self, millis: i64) -> TimeCode {
        self.timeline.canvas().frame_rate.snap(ms(millis))
    }

    fn uuids(&self, refs: &[String]) -> Result<Vec<uuid::Uuid>, String> {
        refs.iter()
            .map(|name| self.target(name).map(|clip| *clip.id.as_uuid()))
            .collect()
    }

    pub(super) fn split_scenes(&mut self, clip: &Clip) -> Result<(), String> {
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
        let commands = montage::scene_cuts(clip, &analysis.scene_cuts, frame);
        if commands.is_empty() {
            return Err("this clip has no change of shot".into());
        }
        self.edit(commands)
    }

    fn set_playback(&mut self, request: &SetPlayback) -> Result<(), String> {
        let explained = |error: contracts::ServiceError| error.to_string();
        if let Some(backwards) = request.backwards {
            let clip = self.target(&request.r#ref)?;
            let command = montage::backward_command(&clip, backwards).map_err(explained)?;
            self.edit(vec![command])?;
        }
        if let Some(percent) = request.speed_percent {
            if !(10..=1000).contains(&percent) {
                return Err("the speed goes from 10 to 1000".into());
            }
            let clip = self.target(&request.r#ref)?.id;
            let speed = Speed::new(u32::from(percent), 100).map_err(|error| error.to_string())?;
            self.edit(vec![EditCommand::SetSpeed {
                clip,
                speed,
                ripple: true,
            }])?;
        }
        if let Some(duration) = request.duration_ms {
            let clip = self.target(&request.r#ref)?;
            let command = montage::fit(&clip, self.moment(duration)).map_err(explained)?;
            self.edit(vec![command])?;
        }
        if let Some(keep) = request.keep_pitch {
            let clip = self.target(&request.r#ref)?;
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
        match &request.ramp {
            Some(points) => self.set_speed_ramp(&request.r#ref, points),
            None => Ok(()),
        }
    }

    fn set_speed_ramp(&mut self, name: &str, points: &[SpeedPoint]) -> Result<(), String> {
        let clip = self.target(name)?;
        let points: Vec<_> = points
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
        let clip = self.target(&request.r#ref)?;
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
            let from = *self.target(&request.from_ref)?.id.as_uuid();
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
