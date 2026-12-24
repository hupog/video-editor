use crate::captions;
use domain::{
    Analysis, AssetCatalog, AssetId, Brief, Clip, ClipId, Content, EditCommand, FrameRate, LinkId,
    Placement, Speed, StyleId, TimeCode, TimeRange, Timeline, Title, ToolSpec, TrackId, TrackKind,
    apply,
};
use schemars::{JsonSchema, schema_for};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

const TITLE_DURATION: TimeCode = TimeCode::from_millis(3000);
const SHORTEST_CLIP: TimeCode = TimeCode::from_millis(400);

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
    #[schemars(description = "New short unique name for this clip, such as c1.")]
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
    #[schemars(description = "Move before this clip. Use an empty string to move to the end.")]
    before_ref: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RemoveClip {
    r#ref: String,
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
struct FinishDraft {
    #[schemars(description = "One or two sentences in the user's language about what was done.")]
    summary: String,
}

fn spec<T: JsonSchema>(name: &str, description: &str) -> ToolSpec {
    let mut input_schema = schema_for!(T).to_value();
    if let Some(object) = input_schema.as_object_mut() {
        object.remove("$schema");
        object.remove("title");
    }
    remove_number_formats(&mut input_schema);
    ToolSpec {
        name: name.into(),
        description: description.into(),
        input_schema,
    }
}

fn remove_number_formats(schema: &mut Value) {
    match schema {
        Value::Object(fields) => {
            if fields.get("type").is_some_and(|kind| kind == "integer") {
                fields.remove("format");
            }
            fields.values_mut().for_each(remove_number_formats);
        }
        Value::Array(items) => items.iter_mut().for_each(remove_number_formats),
        _ => {}
    }
}

pub(crate) fn tools() -> Vec<ToolSpec> {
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
        spec::<SetCaptionStyle>(
            "set_caption_style",
            "Sets the caption style for the whole video.",
        ),
        spec::<FinishDraft>(
            "finish_draft",
            "Validates and closes the edit. Call it last.",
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
    catalog: Arc<AssetCatalog>,
    sources: HashMap<String, (AssetId, Source)>,
    clips: HashMap<String, ClipId>,
    commands: Vec<EditCommand>,
    main: TrackId,
    sound: TrackId,
    titles: TrackId,
    captions: TrackId,
    style: StyleId,
    limits: Option<TimeRange>,
    summary: Option<String>,
}

impl Drafting {
    pub(crate) fn new(
        base: &Timeline,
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
            catalog,
            sources,
            clips: HashMap::new(),
            commands: Vec::new(),
            main: missing(),
            sound: missing(),
            titles: missing(),
            captions: missing(),
            style: StyleId::new("block"),
            limits: brief.map(|brief| brief.duration),
            summary: None,
        };
        if brief.is_some() {
            draft.clear()?;
        }
        draft.prepare_tracks()?;
        let main = draft.timeline.track(draft.main).ok_or("no main track")?;
        draft.clips = main
            .clips
            .iter()
            .enumerate()
            .map(|(index, clip)| (format!("c{}", index + 1), clip.id))
            .collect();
        Ok(draft)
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
                .filter(|track| track.kind == kind)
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

    pub(crate) fn into_commands(self) -> Vec<EditCommand> {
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
                continue;
            };
            let asset = self
                .sources
                .iter()
                .find(|(_, (id, _))| id == asset_id)
                .map_or("?", |(name, _)| name.as_str());
            let _ = writeln!(
                text,
                "{name}: asset {asset} source {}-{} ms, shown at {}-{} ms",
                range.start().as_millis(),
                range.end().as_millis(),
                clip.start.as_millis(),
                clip.end().as_millis()
            );
        }
        text
    }

    fn name_of(&self, id: ClipId) -> &str {
        self.clips
            .iter()
            .find(|(_, clip)| **clip == id)
            .map_or("?", |(name, _)| name.as_str())
    }

    pub(crate) fn call(&mut self, name: &str, input: &Value) -> Result<String, String> {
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
            "finish_draft" => self.finish(parse(input)?),
            _ => Err(format!("unknown tool {name}")),
        }
    }

    fn edit(&mut self, commands: Vec<EditCommand>) -> Result<(), String> {
        self.timeline =
            apply(&self.timeline, &commands, &self.catalog).map_err(|error| error.to_string())?;
        self.commands.extend(commands);
        Ok(())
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

    fn position_before(&self, name: &str) -> Result<TimeCode, String> {
        if name.is_empty() {
            return Ok(self.main_end());
        }
        Ok(self.find(name)?.start)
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
                "clip {name} already says the same, choose other material"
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
        Ok(self.status())
    }

    fn words(&self, asset_ref: &str, from_ms: i64, to_ms: i64) -> HashSet<String> {
        let range = TimeRange::new(TimeCode::from_millis(from_ms), TimeCode::from_millis(to_ms));
        let analysis = self
            .sources
            .get(asset_ref)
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
        let (asset_id, source) = self
            .sources
            .get(asset_ref)
            .ok_or_else(|| format!("unknown asset ref {asset_ref}"))?;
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
        let range = TimeRange::new(from, to).map_err(|error| error.to_string())?;
        let link = LinkId::generate();
        let media = || {
            let content = Content::Asset {
                asset_id: *asset_id,
                source_start: from,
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
        if let Some(analysis) = &source.analysis {
            clips.extend(
                captions::for_segment(&analysis.transcript, range, at, &self.style)
                    .into_iter()
                    .map(|clip| (self.captions, clip)),
            );
        }
        self.edit(vec![EditCommand::AddClips {
            clips,
            placement: Placement::Insert,
        }])?;
        Ok(id)
    }

    fn remove(&mut self, name: &str) -> Result<Clip, String> {
        let clip = self.find(name)?;
        let titles = self.titles_over(&clip);
        let mut clips = vec![clip.id];
        clips.extend(titles);
        self.edit(vec![EditCommand::RemoveClips {
            clips,
            ripple: true,
        }])?;
        self.clips.remove(name);
        Ok(clip)
    }

    fn titles_over(&self, clip: &Clip) -> Vec<ClipId> {
        self.timeline
            .track(self.titles)
            .into_iter()
            .flat_map(|track| &track.clips)
            .filter(|title| {
                matches!(title.content, Content::Title { .. })
                    && title.start >= clip.start
                    && title.end() <= clip.end()
            })
            .map(|title| title.id)
            .collect()
    }

    fn rebuild(
        &mut self,
        name: &str,
        source_ms: Option<(i64, i64)>,
        at: impl FnOnce(&Self, &Clip) -> Result<TimeCode, String>,
    ) -> Result<String, String> {
        let saved = (
            self.timeline.clone(),
            self.commands.len(),
            self.clips.clone(),
        );
        let outcome = (|| {
            let titles = self.title_texts(&self.find(name)?);
            let clip = self.remove(name)?;
            let (Content::Asset { asset_id, .. }, Some(range)) =
                (&clip.content, clip.source_range())
            else {
                return Err("only media clips can change".to_owned());
            };
            let asset_ref = self
                .sources
                .iter()
                .find(|(_, (id, _))| id == asset_id)
                .map(|(asset, _)| asset.clone())
                .ok_or("this clip uses media that is not available")?;
            let (from, to) =
                source_ms.unwrap_or((range.start().as_millis(), range.end().as_millis()));
            let position = at(self, &clip)?;
            let id = self.place(&asset_ref, from, to, position)?;
            self.clips.insert(name.into(), id);
            for text in titles {
                self.title_on(id, &text)?;
            }
            Ok(self.status())
        })();
        if outcome.is_err() {
            self.timeline = saved.0;
            self.commands.truncate(saved.1);
            self.clips = saved.2;
        }
        outcome
    }

    fn title_texts(&self, clip: &Clip) -> Vec<String> {
        self.titles_over(clip)
            .into_iter()
            .filter_map(|id| self.timeline.clip(id))
            .filter_map(|(_, title)| match &title.content {
                Content::Title { title } => Some(title.text.clone()),
                _ => None,
            })
            .collect()
    }

    fn trim_clip(&mut self, request: &TrimClip) -> Result<String, String> {
        let range = (request.source_in_ms, request.source_out_ms);
        self.rebuild(&request.r#ref, Some(range), |_, clip| Ok(clip.start))
    }

    fn move_clip(&mut self, request: &MoveClip) -> Result<String, String> {
        if request.r#ref == request.before_ref {
            return Err("a clip cannot be placed before itself".into());
        }
        self.rebuild(&request.r#ref, None, |draft, _| {
            draft.position_before(&request.before_ref)
        })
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
        self.summary = Some(request.summary);
        Ok("ok".into())
    }
}

fn parse<T: serde::de::DeserializeOwned>(input: &Value) -> Result<T, String> {
    serde_json::from_value(input.clone()).map_err(|error| format!("invalid input: {error}"))
}

#[cfg(test)]
mod tests;
