mod brand;
mod effects;
mod limits;
mod montage;
mod nesting;
pub(crate) mod options;
mod rhythm;

use crate::branding::is_logo_track;
pub(crate) use limits::Limit;

use crate::captions;
use crate::manual::retimed;
use domain::{
    Analysis, Animated, AssetCatalog, AssetId, BrandKit, Brief, Clip, ClipId, Content, Easing,
    Edge, EditCommand, EffectPreset, Fence, FrameRate, Keyframe, LinkId, Placement, SequenceId,
    Speed, StyleId, TimeCode, TimeRange, Timeline, Title, ToolSpec, TrackId, TrackKind, Transform,
    TrimMode, apply,
};
pub(crate) use rhythm::OnlySound;
use schemars::{JsonSchema, schema_for};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

const TITLE_DURATION: TimeCode = TimeCode::from_millis(3000);
const CHECK_CHANGE: &str = "\
Not closed yet. This is the edit as it is now. Check only that the request was done. \
If it was, call finish_draft now without touching anything else. If it was not, correct it and call finish_draft again.";
const SHORTEST_CLIP: TimeCode = TimeCode::from_millis(400);
const TRANSITION: TimeCode = TimeCode::from_millis(500);
const READ_BACK: &str = "\
Not closed yet. This is what the viewer will hear, clip by clip. \
Remove every clip said to the film crew instead of the viewer, such as asking whether the take was good or offering to repeat it, \
and every clip that breaks the request. The last clip must work as an ending. \
Then call finish_draft again; if everything is right, call it now without changes.";

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetPlan {
    hook: String,
    body: String,
    call_to_action: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddClip {
    #[schemars(description = "New short unique name, such as c1.")]
    r#ref: String,
    asset_ref: String,
    source_in_ms: i64,
    source_out_ms: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TrimClip {
    r#ref: String,
    source_in_ms: i64,
    source_out_ms: i64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MoveClip {
    r#ref: String,
    #[schemars(description = "The clip that will come right after it. Empty moves it to the end.")]
    before_ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RemoveClip {
    r#ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RemoveTitle {
    clip_ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddTitle {
    clip_ref: String,
    text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum CaptionStyle {
    Block,
    Karaoke,
    Word,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetCaptionStyle {
    style: CaptionStyle,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetTextDesign {
    #[schemars(
        description = "Color of titles and captions: #RRGGBB or the name of a brand color."
    )]
    #[serde(default)]
    text_color: Option<String>,
    #[schemars(description = "Color of the spoken word in karaoke captions, like text_color.")]
    #[serde(default)]
    highlight_color: Option<String>,
    #[schemars(description = "100 is the normal size. From 40 to 250.")]
    #[serde(default)]
    size_percent: Option<u16>,
    #[schemars(description = "Height of the captions: 5 is the bottom and 95 is the top.")]
    #[serde(default)]
    caption_height_percent: Option<u16>,
    #[schemars(description = "Name of a brand font, or default.")]
    #[serde(default)]
    font: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetZoom {
    r#ref: String,
    #[schemars(description = "100 fills the picture. From 100 to 300.")]
    start_percent: u16,
    #[schemars(description = "The same as the start for no movement.")]
    end_percent: u16,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetSound {
    r#ref: String,
    #[schemars(description = "0 keeps the recorded volume. From -40 to 12.")]
    #[serde(default)]
    volume_db: Option<i8>,
    #[schemars(description = "Removes background noise.")]
    #[serde(default)]
    clean_voice: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NewCaption {
    #[schemars(description = "The caption to change, such as s1.")]
    r#ref: String,
    #[schemars(description = "Its new text. Empty hides the caption.")]
    text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetCaptions {
    captions: Vec<NewCaption>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReadCaptions {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FinishDraft {
    #[schemars(description = "One or two sentences in the user's language about what was done.")]
    summary: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NestClips {
    #[schemars(description = "Clips of the main track that follow each other.")]
    refs: Vec<String>,
    #[schemars(description = "New short unique name, such as n1.")]
    r#ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NestedClip {
    r#ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CloseNested {}

fn color(text: &str) -> Result<[u8; 3], String> {
    let digits = text.trim().trim_start_matches('#');
    let part = |index: usize| {
        digits
            .get(index..index + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
    };
    match (digits.len(), part(0), part(2), part(4)) {
        (6, Some(red), Some(green), Some(blue)) => Ok([red, green, blue]),
        _ => Err(format!("{text} is not a color such as #FFD52E")),
    }
}

pub(crate) fn spec<T: JsonSchema>(name: &str, description: &str) -> ToolSpec {
    let mut input_schema = schema_for!(T).to_value();
    if let Some(object) = input_schema.as_object_mut() {
        object.remove("$schema");
        object.remove("title");
        object
            .entry("properties")
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
    }
    shorten(&mut input_schema);
    write_once(&mut input_schema);
    ToolSpec {
        name: name.into(),
        description: description.into(),
        input_schema,
    }
}

fn is_nothing(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Array(items) => items.is_empty(),
        Value::Number(number) => number.as_i64() == Some(0),
        _ => false,
    }
}

fn shorten(schema: &mut Value) {
    match schema {
        Value::Object(fields) => {
            if fields.get("format").is_some_and(Value::is_string) {
                fields.remove("format");
            }
            let is_width_of_a_number = |limit: &Value| {
                [0, 65_535, -128, 127]
                    .iter()
                    .any(|edge| limit.as_i64() == Some(*edge))
            };
            for limit in ["minimum", "maximum"] {
                if fields.get(limit).is_some_and(is_width_of_a_number) {
                    fields.remove(limit);
                }
            }
            if fields.get("default").is_some_and(is_nothing) {
                fields.remove("default");
            }
            if let Some(Value::Array(kinds)) = fields.get("anyOf")
                && let [Value::Object(own), Value::Object(null)] = &kinds[..]
                && null.get("type").is_some_and(|kind| kind == "null")
            {
                let own = own.clone();
                fields.remove("anyOf");
                fields.extend(own);
            }
            if let Some(Value::Array(kinds)) = fields.get("type")
                && let [kind, Value::String(null)] = &kinds[..]
                && null == "null"
            {
                let kind = kind.clone();
                fields.insert("type".into(), kind);
            }
            fields.values_mut().for_each(shorten);
        }
        Value::Array(items) => items.iter_mut().for_each(shorten),
        _ => {}
    }
}

fn write_once(schema: &mut Value) {
    let definitions = schema
        .as_object_mut()
        .and_then(|fields| fields.remove("$defs"));
    let Some(Value::Object(mut definitions)) = definitions else {
        return;
    };
    let count = |value: &Value, name: &str| {
        let pointer = format!("\"#/$defs/{name}\"");
        value.to_string().matches(&pointer).count()
    };
    let names: Vec<String> = definitions.keys().cloned().collect();
    for name in names {
        let Some(own) = definitions.remove(&name) else {
            continue;
        };
        let inside: usize = definitions.values().map(|other| count(other, &name)).sum();
        if inside + count(schema, &name) == 1 {
            place_definition(schema, &name, &own);
            definitions
                .values_mut()
                .for_each(|other| place_definition(other, &name, &own));
        } else {
            definitions.insert(name, own);
        }
    }
    if !definitions.is_empty()
        && let Some(fields) = schema.as_object_mut()
    {
        fields.insert("$defs".into(), Value::Object(definitions));
    }
}

fn place_definition(schema: &mut Value, name: &str, own: &Value) {
    match schema {
        Value::Object(fields) => {
            let pointer = format!("#/$defs/{name}");
            if fields.get("$ref").and_then(Value::as_str) == Some(&pointer) {
                fields.remove("$ref");
                for (key, value) in own.as_object().into_iter().flatten() {
                    fields.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
            fields
                .values_mut()
                .for_each(|field| place_definition(field, name, own));
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| place_definition(item, name, own)),
        _ => {}
    }
}

fn tools(kit: &BrandKit) -> Vec<ToolSpec> {
    let mut tools = editing_tools();
    tools.extend(montage::tools());
    tools.extend(rhythm::tools());
    tools.push(effects::tool());
    tools.extend(options::tools());
    tools.extend(brand::tools(kit));
    tools.push(spec::<FinishDraft>(
        "finish_draft",
        "Validates and closes the edit. Call it last.",
    ));
    tools
}

fn editing_tools() -> Vec<ToolSpec> {
    vec![
        spec::<SetPlan>("set_plan", "Records the narrative plan before editing."),
        spec::<AddClip>(
            "add_clip",
            "Adds a piece of source media at the end of the main track, with its audio and captions. Times are milliseconds in the source. Call it in the order the video must play.",
        ),
        spec::<TrimClip>(
            "trim_clip",
            "Changes which part of the source a clip shows. Later clips move to stay adjacent.",
        ),
        spec::<MoveClip>(
            "move_clip",
            "Changes the position of a clip in the main track.",
        ),
        spec::<RemoveClip>("remove_clip", "Removes a clip and closes the gap."),
        spec::<AddTitle>("add_title", "Shows a title over the start of a clip."),
        spec::<RemoveTitle>("remove_title", "Removes the titles shown over a clip."),
        spec::<SetCaptionStyle>(
            "set_caption_style",
            "Sets the caption style for the whole video.",
        ),
        spec::<SetTextDesign>(
            "set_text_design",
            "Changes the color, size and height of every title and caption.",
        ),
        spec::<effects::SetTransition>(
            "set_transition",
            "Sets how a clip appears after the previous one.",
        ),
        spec::<SetZoom>(
            "set_zoom",
            "Enlarges the picture of a clip, still or moving slowly.",
        ),
        spec::<SetSound>(
            "set_sound",
            "Changes the volume of a clip or cleans its voice.",
        ),
        spec::<ReadCaptions>(
            "read_captions",
            "Lists the captions on screen with their refs and texts.",
        ),
        spec::<SetCaptions>(
            "set_captions",
            "Changes the text of captions, to translate or correct them, or hides them. Each one keeps its time. Send many in one call.",
        ),
        spec::<NestClips>(
            "nest_clips",
            "Turns several clips, with their sound, titles and captions, into one clip.",
        ),
        spec::<NestedClip>(
            "unnest_clip",
            "Puts the clips of a nested clip back in the timeline.",
        ),
        spec::<NestedClip>(
            "open_nested",
            "Opens a nested clip to edit what is inside. The other tools then work inside, with the refs that this one returns.",
        ),
        spec::<CloseNested>(
            "close_nested",
            "Goes back from the open nested clip to the edit that contains it.",
        ),
    ]
}

pub(crate) struct Source {
    pub(crate) name: String,
    pub(crate) duration: Option<TimeCode>,
    pub(crate) has_audio: bool,
    pub(crate) analysis: Option<Analysis>,
}

pub(crate) struct Drafting {
    timeline: Timeline,
    project: Timeline,
    scope: Option<SequenceId>,
    outer: Vec<Option<SequenceId>>,
    catalog: Arc<AssetCatalog>,
    sources: HashMap<String, (AssetId, Source)>,
    clips: HashMap<String, ClipId>,
    caption_refs: Vec<ClipId>,
    other_refs: Vec<ClipId>,
    library: options::Library,
    followed: Vec<options::Followed>,
    commands: Vec<EditCommand>,
    main: TrackId,
    sound: TrackId,
    titles: TrackId,
    captions: TrackId,
    style: StyleId,
    limits: Option<TimeRange>,
    read_back: bool,
    summary: Option<String>,
    base: Timeline,
    sounds: rhythm::Sounds,
    kit: BrandKit,
    brand_choice: Option<bool>,
    presets: Vec<EffectPreset>,
    fence: Option<Fence>,
    prepared: usize,
}

impl Drafting {
    pub(crate) fn new(
        base: &Timeline,
        scope: Option<SequenceId>,
        catalog: Arc<AssetCatalog>,
        sources: Vec<(AssetId, Source)>,
        brief: Option<&Brief>,
    ) -> Result<Self, String> {
        let sources = sources
            .into_iter()
            .enumerate()
            .map(|(index, source)| (format!("a{}", index + 1), source))
            .collect();
        let missing = TrackId::generate;
        let mut draft = Self {
            timeline: base.clone(),
            project: base.clone(),
            scope,
            outer: Vec::new(),
            catalog,
            sources,
            clips: HashMap::new(),
            caption_refs: Vec::new(),
            other_refs: Vec::new(),
            library: options::Library::default(),
            followed: Vec::new(),
            commands: Vec::new(),
            main: missing(),
            sound: missing(),
            titles: missing(),
            captions: missing(),
            style: StyleId::new("block"),
            limits: brief.map(|brief| brief.duration),
            read_back: false,
            summary: None,
            base: base.clone(),
            sounds: rhythm::Sounds::default(),
            kit: BrandKit::default(),
            brand_choice: None,
            presets: Vec::new(),
            fence: None,
            prepared: 0,
        };
        if brief.is_some() {
            draft.clear()?;
        }
        draft.enter(scope)?;
        draft.base = draft.timeline.clone();
        Ok(draft)
    }

    pub(crate) fn tools(&self) -> Vec<ToolSpec> {
        tools(&self.kit)
    }

    fn clear(&mut self) -> Result<(), String> {
        let clips: Vec<_> = self
            .timeline
            .clips()
            .filter(|(track, _)| !track.state.locked)
            .map(|(_, clip)| clip.id)
            .collect();
        if clips.is_empty() {
            return Ok(());
        }
        self.edit(vec![EditCommand::RemoveClips {
            clips,
            ripple: false,
        }])
    }

    fn prepare_tracks(&mut self) -> Result<(), String> {
        let existing = |kind, position: usize| {
            self.timeline
                .tracks()
                .iter()
                .filter(|track| track.kind == kind && !track.state.locked && !is_logo_track(track))
                .nth(position)
                .map(|track| track.id)
        };
        let found = [
            existing(TrackKind::Video, 0),
            existing(TrackKind::Video, 1),
            existing(TrackKind::Audio, 0),
            existing(TrackKind::Caption, 0),
        ];
        let kinds = [
            (TrackKind::Video, "V1"),
            (TrackKind::Video, "V2"),
            (TrackKind::Audio, "A1"),
            (TrackKind::Caption, "Subtítulos"),
        ];
        let targets = [self.main, self.titles, self.sound, self.captions];
        let mut resolved = targets;
        for (index, (kind, name)) in kinds.into_iter().enumerate() {
            if let Some(id) = found[index] {
                resolved[index] = id;
            } else {
                self.edit(vec![EditCommand::AddTrack {
                    id: targets[index],
                    kind,
                    name: name.into(),
                    index: usize::MAX,
                }])?;
            }
        }
        [self.main, self.titles, self.sound, self.captions] = resolved;
        Ok(())
    }

    pub(crate) const fn scope(&self) -> Option<SequenceId> {
        self.scope
    }

    pub(crate) const fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    pub(crate) fn into_commands(self) -> Vec<EditCommand> {
        if self.fence.is_some() && self.commands.len() == self.prepared {
            return Vec::new();
        }
        self.commands
    }

    pub(crate) fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }

    pub(crate) fn describe_sources(&self) -> String {
        let mut names: Vec<_> = self.sources.keys().collect();
        names.sort_by_key(|name| (name.len(), (*name).clone()));
        let mut text = String::new();
        for name in names {
            let (_, source) = &self.sources[name];
            let length = source
                .duration
                .map_or_else(|| "still".into(), |time| format!("{} ms", time.as_millis()));
            let _ = writeln!(text, "Asset {name}: {} ({length})", source.name);
            let Some(analysis) = &source.analysis else {
                continue;
            };
            for segment in &analysis.transcript.segments {
                let _ = writeln!(
                    text,
                    "[{}-{}] {}",
                    segment.range.start().as_millis(),
                    segment.range.end().as_millis(),
                    segment.text.trim()
                );
            }
        }
        text.push_str(&self.describe_sounds());
        text
    }

    pub(crate) fn describe_timeline(&self) -> String {
        let mut text = String::new();
        let Some(main) = self.timeline.track(self.main) else {
            return text;
        };
        for clip in &main.clips {
            let name = self.name_of(clip.id);
            let (Content::Asset { asset_id, .. }, Some(range)) =
                (&clip.content, clip.source_range())
            else {
                text.push_str(&self.describe_nested(clip));
                text.push_str(&Self::describe_look(clip));
                continue;
            };
            let asset = self
                .sources
                .iter()
                .find(|(_, (id, _))| id == asset_id)
                .map_or("?", |(name, _)| name.as_str());
            let _ = writeln!(
                text,
                "{name}: asset {asset} source {}-{} ms, shown at {}-{} ms{}, says: {}",
                range.start().as_millis(),
                range.end().as_millis(),
                clip.start.as_millis(),
                clip.end().as_millis(),
                montage::notes(clip),
                self.spoken(clip)
            );
            text.push_str(&Self::describe_look(clip));
            for id in self.titles_over(clip) {
                if let Some((_, title)) = self.timeline.clip(id)
                    && let Content::Title { title } = &title.content
                {
                    let _ = writeln!(text, "  title over {name}: {}", title.text);
                }
            }
        }
        text.push_str(&self.describe_music());
        let captions = self.describe_captions();
        if !captions.is_empty() {
            let _ = write!(text, "Captions on screen:\n{captions}");
        }
        if !self.presets.is_empty() {
            let _ = writeln!(text, "{}", self.describe_presets());
        }
        text.push_str(&self.describe_others());
        text
    }

    fn name_of(&self, id: ClipId) -> &str {
        self.clips
            .iter()
            .find(|(_, clip)| **clip == id)
            .map_or("?", |(name, _)| name.as_str())
    }

    pub(crate) fn call(&mut self, name: &str, input: &Value) -> Result<String, String> {
        if self.fence.is_some() {
            self.call_within_limits(name, input)
        } else {
            self.call_tool(name, input)
        }
    }

    fn call_tool(&mut self, name: &str, input: &Value) -> Result<String, String> {
        match name {
            "set_plan" => {
                let plan: SetPlan = parse(input)?;
                tracing::debug!(
                    hook = plan.hook.len(),
                    body = plan.body.len(),
                    call_to_action = plan.call_to_action.len(),
                    "plan received"
                );
                Ok("ok".into())
            }
            "add_clip" => self.add_clip(parse(input)?),
            "trim_clip" => self.trim_clip(&parse(input)?),
            "move_clip" => self.move_clip(&parse(input)?),
            "remove_clip" => {
                let request: RemoveClip = parse(input)?;
                self.remove(&request.r#ref)?;
                Ok(self.status())
            }
            "add_title" => self.add_title(&parse(input)?),
            "remove_title" => {
                let request: RemoveTitle = parse(input)?;
                let clips = self.titles_over(&self.find(&request.clip_ref)?);
                if clips.is_empty() {
                    return Err(format!("clip {} has no title", request.clip_ref));
                }
                self.edit(vec![EditCommand::RemoveClips {
                    clips,
                    ripple: false,
                }])?;
                Ok("ok".into())
            }
            "set_caption_style" => {
                let request: SetCaptionStyle = parse(input)?;
                self.style = StyleId::new(match request.style {
                    CaptionStyle::Block => "block",
                    CaptionStyle::Karaoke => "karaoke",
                    CaptionStyle::Word => "word",
                });
                self.edit(vec![EditCommand::SetCaptionStyle {
                    track: self.captions,
                    style: self.style.clone(),
                }])?;
                Ok("ok".into())
            }
            "set_text_design" => self.set_text_design(&parse(input)?),
            "set_transition" => self.set_transition(&parse(input)?),
            "set_zoom" => self.set_zoom(&parse(input)?),
            "set_sound" => self.set_sound(&parse(input)?),
            "read_captions" => {
                let ReadCaptions {} = parse(input)?;
                Ok(self.describe_captions())
            }
            "set_captions" => self.set_captions(&parse(input)?),
            "set_music" => self.set_music(&parse(input)?),
            "cut_on_beat" => self.cut_on_beat(&parse(input)?),
            "remove_pauses" => self.remove_pauses(&parse(input)?),
            "nest_clips" => self.nest_clips(parse(input)?),
            "unnest_clip" => {
                let request: NestedClip = parse(input)?;
                self.unnest_clip(&request.r#ref)
            }
            "open_nested" => {
                let request: NestedClip = parse(input)?;
                self.open_nested(&request.r#ref)
            }
            "close_nested" => {
                let CloseNested {} = parse(input)?;
                self.close_nested()
            }
            "use_brand_template" => self.use_brand_template(input),
            "set_brand" => self.set_brand(input),
            "finish_draft" => self.finish(parse(input)?),
            "set_effect" => self.set_effect(&parse(input)?),
            _ => self.call_montage(name, input),
        }
    }

    fn set_text_design(&mut self, request: &SetTextDesign) -> Result<String, String> {
        let mut style = self.timeline.text_style().clone();
        if let Some(text) = &request.text_color {
            style.fill = self.color(text)?;
        }
        if let Some(text) = &request.highlight_color {
            style.accent = self.color(text)?;
        }
        if let Some(size) = request.size_percent {
            style.size = f32::from(size) / 100.0;
        }
        if let Some(height) = request.caption_height_percent {
            style.caption_height = 1.0 - f32::from(height) / 100.0;
        }
        if let Some(name) = &request.font {
            style.font = self.font(name)?;
        }
        self.edit(vec![EditCommand::SetTextStyle { style }])?;
        Ok("ok".into())
    }

    fn set_zoom(&mut self, request: &SetZoom) -> Result<String, String> {
        let (start, end) = (request.start_percent, request.end_percent);
        if ![start, end].iter().all(|zoom| (100..=300).contains(zoom)) {
            return Err("a zoom goes from 100 to 300".into());
        }
        let clip = self.target(&request.r#ref)?;
        let keyframe = |at, zoom| Keyframe {
            at,
            value: f32::from(zoom) / 100.0,
            easing: Easing::Linear,
        };
        let scale = if start == end {
            Animated::Fixed(f32::from(start) / 100.0)
        } else {
            Animated::Keyframes(vec![
                keyframe(TimeCode::ZERO, start),
                keyframe(clip.duration, end),
            ])
        };
        self.edit(vec![EditCommand::SetTransform {
            clip: clip.id,
            transform: Transform {
                scale,
                ..clip.transform.clone()
            },
        }])?;
        Ok("ok".into())
    }

    fn set_sound(&mut self, request: &SetSound) -> Result<String, String> {
        let audio = self.sounding(&self.target(&request.r#ref)?)?;
        let mut sound = audio.sound.clone();
        if let Some(volume) = request.volume_db {
            if !(-40..=12).contains(&volume) {
                return Err("the volume goes from -40 to 12".into());
            }
            sound.gain_db = Animated::Fixed(f32::from(volume));
        }
        if let Some(clean) = request.clean_voice {
            sound.clean_voice = clean;
        }
        let clip = audio.id;
        self.edit(vec![EditCommand::SetSound { clip, sound }])?;
        Ok("ok".into())
    }

    fn edit(&mut self, commands: Vec<EditCommand>) -> Result<(), String> {
        self.edit_project(EditCommand::inside(self.scope, commands))
    }

    fn edit_project(&mut self, commands: Vec<EditCommand>) -> Result<(), String> {
        self.project =
            apply(&self.project, &commands, &self.catalog).map_err(|error| error.to_string())?;
        self.look();
        self.commands.extend(commands);
        self.name_captions();
        self.name_others();
        Ok(())
    }

    fn captions_in_order(&self) -> Vec<&Clip> {
        let mut captions: Vec<_> = self
            .timeline
            .clips()
            .filter(|(track, _)| track.kind == TrackKind::Caption)
            .map(|(_, clip)| clip)
            .collect();
        captions.sort_by_key(|clip| clip.start);
        captions
    }

    fn name_captions(&mut self) {
        let new: Vec<_> = self
            .captions_in_order()
            .into_iter()
            .map(|clip| clip.id)
            .filter(|id| !self.caption_refs.contains(id))
            .collect();
        self.caption_refs.extend(new);
    }

    fn describe_captions(&self) -> String {
        let mut text = String::new();
        for clip in self.captions_in_order() {
            let position = self.caption_refs.iter().position(|id| *id == clip.id);
            if let (Content::Caption { words, .. }, Some(index)) = (&clip.content, position) {
                let words: Vec<_> = words.iter().map(|word| word.text.as_str()).collect();
                let _ = writeln!(text, "s{}: {}", index + 1, words.join(" "));
            }
        }
        text
    }

    fn set_captions(&mut self, request: &SetCaptions) -> Result<String, String> {
        let mut commands = Vec::with_capacity(request.captions.len());
        let mut hidden = Vec::new();
        for caption in &request.captions {
            let name = &caption.r#ref;
            let (_, clip) = name
                .strip_prefix('s')
                .and_then(|number| number.parse::<usize>().ok())
                .and_then(|number| self.caption_refs.get(number.checked_sub(1)?))
                .and_then(|id| self.timeline.clip(*id))
                .ok_or_else(|| format!("unknown caption ref {name}, use read_captions"))?;
            let Content::Caption { words, .. } = &clip.content else {
                return Err(format!("{name} is not a caption"));
            };
            if caption.text.trim().is_empty() {
                hidden.push(clip.id);
            } else {
                commands.push(EditCommand::SetCaptionWords {
                    clip: clip.id,
                    words: retimed(words, &caption.text, clip.duration),
                });
            }
        }
        if !hidden.is_empty() {
            commands.push(EditCommand::RemoveClips {
                clips: hidden,
                ripple: false,
            });
        }
        if commands.is_empty() {
            return Err("no captions were given".into());
        }
        self.edit(commands)?;
        Ok(format!(
            "ok, {} of {} captions changed",
            request.captions.len(),
            self.captions_in_order().len()
        ))
    }

    fn main_end(&self) -> TimeCode {
        self.timeline
            .track(self.main)
            .map_or(TimeCode::ZERO, domain::Track::end)
    }

    fn status(&self) -> String {
        let order: Vec<_> = self
            .timeline
            .track(self.main)
            .into_iter()
            .flat_map(|track| &track.clips)
            .map(|clip| self.name_of(clip.id))
            .collect();
        format!(
            "ok, order: {}, total duration {:.1}s",
            order.join(" "),
            self.main_end().as_seconds()
        )
    }

    fn find(&self, name: &str) -> Result<Clip, String> {
        self.clips
            .get(name)
            .and_then(|id| self.timeline.clip(*id))
            .map(|(_, clip)| clip.clone())
            .ok_or_else(|| format!("unknown clip ref {name}"))
    }

    fn add_clip(&mut self, request: AddClip) -> Result<String, String> {
        if self.clips.contains_key(&request.r#ref) {
            return Err(format!(
                "ref {} already exists, use trim_clip or another ref",
                request.r#ref
            ));
        }
        let spoken = self.words(
            &request.asset_ref,
            request.source_in_ms,
            request.source_out_ms,
        );
        if let Some(name) = self.clip_saying(&spoken) {
            return Err(format!(
                "not added: clip {name} already says the same; choose other material or call finish_draft"
            ));
        }
        let at = self.main_end();
        let id = self.place(
            &request.asset_ref,
            request.source_in_ms,
            request.source_out_ms,
            at,
        )?;
        self.clips.insert(request.r#ref, id);
        if let Some(next) = self.first_protected_after() {
            self.reorder(id, Some(next))?;
        }
        Ok(self.status())
    }

    fn words(&self, asset_ref: &str, from_ms: i64, to_ms: i64) -> HashSet<String> {
        let range = TimeRange::new(TimeCode::from_millis(from_ms), TimeCode::from_millis(to_ms));
        let analysis = self
            .source(asset_ref)
            .ok()
            .and_then(|(_, source)| source.analysis.as_ref());
        let (Ok(range), Some(analysis)) = (range, analysis) else {
            return HashSet::new();
        };
        analysis
            .transcript
            .words_within(range)
            .map(|word| {
                word.text
                    .chars()
                    .filter(|letter| letter.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect()
            })
            .collect()
    }

    fn clip_saying(&self, words: &HashSet<String>) -> Option<&str> {
        if words.len() < 4 {
            return None;
        }
        self.clips.iter().find_map(|(name, id)| {
            let (_, clip) = self.timeline.clip(*id)?;
            let range = clip.source_range()?;
            let Content::Asset { asset_id, .. } = &clip.content else {
                return None;
            };
            let (asset_ref, _) = self.sources.iter().find(|(_, (id, _))| id == asset_id)?;
            let other = self.words(
                asset_ref,
                range.start().as_millis(),
                range.end().as_millis(),
            );
            let shared = words.intersection(&other).count();
            (shared * 5 >= words.len() * 4).then_some(name.as_str())
        })
    }

    fn place(
        &mut self,
        asset_ref: &str,
        from_ms: i64,
        to_ms: i64,
        at: TimeCode,
    ) -> Result<ClipId, String> {
        let (_, source) = self.source(asset_ref)?;
        let range = self.checked_range(source, from_ms, to_ms)?;
        let (asset_id, source) = self.source(asset_ref)?;
        let link = LinkId::generate();
        let media = || {
            let content = Content::Asset {
                asset_id: *asset_id,
                source_start: range.start(),
                speed: Speed::NORMAL,
            };
            let mut clip = Clip::new(ClipId::generate(), at, range.duration(), content);
            clip.link = Some(link);
            clip
        };
        let picture = media();
        let id = picture.id;
        let mut clips = vec![(self.main, picture)];
        if source.has_audio {
            clips.push((self.sound, media()));
        }
        clips.extend(self.captions_for(source, range, at));
        let free = clips.iter().all(|(track, clip)| {
            self.timeline.track(*track).is_none_or(|track| {
                track
                    .clips
                    .iter()
                    .all(|other| other.end() <= clip.start || other.start >= clip.end())
            })
        });
        let placement = if free {
            Placement::Strict
        } else {
            Placement::Insert
        };
        self.edit(vec![EditCommand::AddClips { clips, placement }])?;
        Ok(id)
    }

    fn source(&self, asset_ref: &str) -> Result<&(AssetId, Source), String> {
        self.sources
            .get(asset_ref)
            .or_else(|| {
                self.sources
                    .values()
                    .find(|(_, source)| source.name == asset_ref)
            })
            .ok_or_else(|| {
                let mut known: Vec<_> = self.sources.keys().map(String::as_str).collect();
                known.sort_unstable();
                format!(
                    "unknown asset ref {asset_ref}, use one of: {}",
                    known.join(", ")
                )
            })
    }

    fn checked_range(
        &self,
        source: &Source,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<TimeRange, String> {
        let rate: FrameRate = self.timeline.canvas().frame_rate;
        let from = rate.snap(TimeCode::from_millis(from_ms));
        let limit = source
            .duration
            .unwrap_or(TimeCode::from_millis(i64::MAX / 1_000_000));
        let mut to = rate.snap(TimeCode::from_millis(to_ms));
        if to > limit && TimeCode::from_millis(to_ms) <= limit + rate.frame_duration() {
            to = rate.time_of_frame(rate.nearest_frame(limit) - 1);
        }
        if from.is_negative() || to > limit || to - from < SHORTEST_CLIP {
            return Err(format!(
                "range must satisfy 0 <= in < out <= {} and last at least {} ms",
                limit.as_millis(),
                SHORTEST_CLIP.as_millis()
            ));
        }
        TimeRange::new(from, to).map_err(|error| error.to_string())
    }

    fn captions_for(
        &self,
        source: &Source,
        range: TimeRange,
        at: TimeCode,
    ) -> Vec<(TrackId, Clip)> {
        source.analysis.as_ref().map_or_else(Vec::new, |analysis| {
            captions::for_segment(&analysis.transcript, range, at, &self.style)
                .into_iter()
                .map(|clip| (self.captions, clip))
                .collect()
        })
    }

    fn block(&self, main: &Clip) -> Vec<(TrackId, Clip)> {
        self.timeline
            .clips()
            .filter(|(track, clip)| {
                let inside = clip.start >= main.start
                    && clip.start < main.end()
                    && (track.kind == TrackKind::Caption || clip.end() <= main.end());
                let linked = clip.link.is_some() && clip.link == main.link;
                let follows = track.id != self.main && !track.state.locked && inside;
                clip.id == main.id || linked || follows
            })
            .map(|(track, clip)| (track.id, clip.clone()))
            .collect()
    }

    fn remove(&mut self, name: &str) -> Result<(), String> {
        let clip = self.find(name)?;
        let clips = self
            .block(&clip)
            .into_iter()
            .map(|(_, clip)| clip.id)
            .collect();
        self.edit(vec![EditCommand::RemoveClips {
            clips,
            ripple: true,
        }])?;
        self.clips.remove(name);
        Ok(())
    }

    fn atomically(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<String, String> {
        let (project, commands) = (self.project.clone(), self.commands.len());
        match change(self) {
            Ok(()) => Ok(self.status()),
            Err(error) => {
                self.project = project;
                self.look();
                self.commands.truncate(commands);
                Err(error)
            }
        }
    }

    fn trim_clip(&mut self, request: &TrimClip) -> Result<String, String> {
        self.atomically(|draft| draft.retime(request))
    }

    fn retime(&mut self, request: &TrimClip) -> Result<(), String> {
        let clip = self.find(&request.r#ref)?;
        let (
            Content::Asset {
                asset_id, speed, ..
            },
            Some(old),
        ) = (&clip.content, clip.source_range())
        else {
            return Err("only media clips can change".into());
        };
        if !clip.pace.is_steady() {
            return Err("this clip has its own speed ramp, still or backwards playback; put its speed back to normal with copy_settings first".into());
        }
        let speed = *speed;
        let asset_ref = self
            .sources
            .iter()
            .find(|(_, (id, _))| id == asset_id)
            .map(|(name, _)| name.clone())
            .ok_or("this clip uses media that is not available")?;
        let (_, source) = self.source(&asset_ref)?;
        let new = self.checked_range(source, request.source_in_ms, request.source_out_ms)?;
        let titles = self.titles_over(&clip);
        let rate = self.timeline.canvas().frame_rate;
        let start = rate.snap(speed.source_to_timeline(new.start() - old.start()));
        let end = rate.snap(speed.source_to_timeline(new.end() - old.end()));
        let mut trims = [(Edge::Start, start), (Edge::End, end)];
        if end > TimeCode::ZERO {
            trims.reverse();
        }
        for (edge, delta) in trims {
            if delta != TimeCode::ZERO {
                self.edit(vec![EditCommand::Trim {
                    clip: clip.id,
                    edge,
                    delta,
                    mode: TrimMode::Ripple,
                }])?;
            }
        }
        let clip = self.find(&request.r#ref)?;
        if speed == Speed::NORMAL {
            self.caption_exposed(&asset_ref, &clip, old)?;
        }
        self.fit_titles(&titles, &clip)
    }

    fn caption_exposed(
        &mut self,
        asset_ref: &str,
        clip: &Clip,
        old: TimeRange,
    ) -> Result<(), String> {
        let new = clip.source_range().ok_or("only media clips can change")?;
        let (_, source) = self.source(asset_ref)?;
        let exposed = [
            (new.start(), new.end().min(old.start())),
            (new.start().max(old.end()), new.end()),
        ];
        let clips: Vec<_> = exposed
            .into_iter()
            .filter(|(from, to)| to > from)
            .filter_map(|(from, to)| TimeRange::new(from, to).ok())
            .flat_map(|range| {
                let at = clip.start + (range.start() - new.start());
                self.captions_for(source, range, at)
            })
            .collect();
        if clips.is_empty() {
            return Ok(());
        }
        self.edit(vec![EditCommand::AddClips {
            clips,
            placement: Placement::Overwrite,
        }])
    }

    fn titles_over(&self, clip: &Clip) -> Vec<ClipId> {
        self.block(clip)
            .into_iter()
            .filter(|(_, clip)| matches!(clip.content, Content::Title { .. }))
            .map(|(_, clip)| clip.id)
            .collect()
    }

    fn fit_titles(&mut self, titles: &[ClipId], clip: &Clip) -> Result<(), String> {
        for id in titles {
            let Some((_, title)) = self.timeline.clip(*id) else {
                continue;
            };
            let command = if title.start >= clip.end() || title.start < clip.start {
                EditCommand::RemoveClips {
                    clips: vec![*id],
                    ripple: false,
                }
            } else if title.end() > clip.end() {
                EditCommand::Trim {
                    clip: *id,
                    edge: Edge::End,
                    delta: clip.end() - title.end(),
                    mode: TrimMode::Normal,
                }
            } else {
                continue;
            };
            self.edit(vec![command])?;
        }
        Ok(())
    }

    fn move_clip(&mut self, request: &MoveClip) -> Result<String, String> {
        if request.r#ref == request.before_ref {
            return Err("a clip cannot be placed before itself".into());
        }
        let moved = self.find(&request.r#ref)?.id;
        let before = if request.before_ref.is_empty() {
            None
        } else {
            Some(self.find(&request.before_ref)?.id)
        };
        self.atomically(|draft| draft.reorder(moved, before))
    }

    fn reorder(&mut self, moved: ClipId, before: Option<ClipId>) -> Result<(), String> {
        let main = self.timeline.track(self.main).ok_or("no main track")?;
        let first = main.clips.first().ok_or("the timeline is empty")?.id;
        let mut previous_end = TimeCode::ZERO;
        let mut blocks: Vec<_> = main
            .clips
            .iter()
            .map(|clip| {
                let gap = clip.start - previous_end;
                previous_end = clip.end();
                (clip.id, gap, clip.clone(), self.block(clip))
            })
            .collect();
        let from = blocks
            .iter()
            .position(|(id, ..)| *id == moved)
            .ok_or("only clips of the main track can move")?;
        let block = blocks.remove(from);
        let to = before.map_or(Some(blocks.len()), |before| {
            blocks.iter().position(|(id, ..)| *id == before)
        });
        blocks.insert(to.ok_or("unknown destination")?, block);
        let mut at = TimeCode::ZERO;
        let mut clips = Vec::new();
        for (_, gap, main, block) in blocks {
            at += gap;
            let delta = at - main.start;
            at += main.duration;
            if delta != TimeCode::ZERO {
                clips.extend(block.into_iter().map(|(track, mut clip)| {
                    clip.start += delta;
                    (track, clip)
                }));
            }
        }
        if clips.is_empty() {
            return Err(format!(
                "nothing changed: {}. If this is the requested order, call finish_draft now. To make a clip the first one, use before_ref {}",
                self.status().trim_start_matches("ok, "),
                self.name_of(first)
            ));
        }
        self.edit(vec![
            EditCommand::RemoveClips {
                clips: clips.iter().map(|(_, clip)| clip.id).collect(),
                ripple: false,
            },
            EditCommand::AddClips {
                clips,
                placement: Placement::Strict,
            },
        ])
    }

    fn add_title(&mut self, request: &AddTitle) -> Result<String, String> {
        if request.text.trim().is_empty() {
            return Err("the title is empty".into());
        }
        let clip = self.find(&request.clip_ref)?;
        self.title_on(clip.id, &request.text)?;
        Ok("ok".into())
    }

    fn title_on(&mut self, clip: ClipId, text: &str) -> Result<(), String> {
        let (_, clip) = self.timeline.clip(clip).ok_or("unknown clip")?;
        let title = Clip::new(
            ClipId::generate(),
            clip.start,
            clip.duration.min(TITLE_DURATION),
            Content::Title {
                title: Title {
                    text: text.trim().into(),
                    style: StyleId::new("title"),
                },
            },
        );
        self.edit(vec![EditCommand::AddClips {
            clips: vec![(self.titles, title)],
            placement: Placement::Overwrite,
        }])
    }

    fn finish(&mut self, request: FinishDraft) -> Result<String, String> {
        if let Some(first) = self.outer.first().copied() {
            self.outer.clear();
            self.enter(first)?;
        }
        self.fit_music()?;
        let duration = self.main_end();
        if duration == TimeCode::ZERO {
            return Err("the timeline is empty".into());
        }
        if let Some(limits) = self.limits
            && !(limits.start() <= duration && duration <= limits.end())
        {
            return Err(format!(
                "duration is {:.1}s, it must be between {:.0}s and {:.0}s; add, trim or remove clips and call finish_draft again",
                duration.as_seconds(),
                limits.start().as_seconds(),
                limits.end().as_seconds()
            ));
        }
        if !self.read_back {
            self.read_back = true;
            return Ok(if self.limits.is_some() {
                format!("{READ_BACK}\n{}", self.script())
            } else {
                format!("{CHECK_CHANGE}\n{}", self.describe_timeline())
            });
        }
        self.summary = Some(request.summary);
        Ok("ok".into())
    }

    fn script(&self) -> String {
        let clips = self.timeline.track(self.main).map(|track| &track.clips);
        clips
            .into_iter()
            .flatten()
            .fold(String::new(), |mut text, clip| {
                let spoken = self.spoken(clip);
                let _ = writeln!(text, "{}: {spoken}", self.name_of(clip.id));
                text
            })
    }

    fn spoken(&self, clip: &Clip) -> String {
        let (Content::Asset { asset_id, .. }, Some(range)) = (&clip.content, clip.source_range())
        else {
            return self.spoken_inside(clip);
        };
        let words = self
            .sources
            .values()
            .find(|(id, _)| id == asset_id)
            .and_then(|(_, source)| source.analysis.as_ref())
            .into_iter()
            .flat_map(|analysis| analysis.transcript.words_within(range))
            .map(|word| word.text.trim());
        words.collect::<Vec<_>>().join(" ")
    }
}

fn parse<T: serde::de::DeserializeOwned>(input: &Value) -> Result<T, String> {
    serde_json::from_value(input.clone()).map_err(|error| format!("invalid input: {error}"))
}

#[cfg(test)]
mod tests;
