pub(crate) mod brand;
pub(crate) mod examples;
pub(crate) mod graphics;
pub(crate) mod posts;
pub(crate) mod sound;
pub(crate) mod support;
pub(crate) mod toolbox;
pub(crate) mod web;

use crate::colors;
use crate::effects::{self, transition_style};
use crate::montage;
use contracts::{
    AiConnectionDto, AiModelDto, AiSettingsDto, AssetDto, BriefDto, CaptionLook, ClipDto, ClipKind,
    ColorDto, EditorialProfileDto, HabitDto, KeyDto, KeyframeDto, LookDto, LookProperty, LutDto,
    MarkerDto, MaskDto, MaskShapeDto, NestedDto, PreferenceDto, ServiceError, TextStyleDto,
    TimelineDto, TrackDto, TrackType, TransitionDto, VoiceScriptDto, VolumeDto,
};
use domain::{
    AiChoices, AiError, Animated, Asset, AssetId, Brief, Clip, Connection, Content, Credit,
    EXPORTS_TO_LEARN, EditError, EditorialProfile, ExportRequest, Habit, History, KeyScreen,
    Marker, MaskShape, MediaError, MediaKind, ModelChoice, Preference, ProjectId, Ratings,
    Sequence, StorageError, StyleId, TextStyle, TimeCode, TimeRange, Timeline, Track, TrackKind,
    VoiceScript,
};
use std::collections::HashSet;
use uuid::Uuid;

const MISSING_FILE: &str = "a media file is missing: ";

pub(crate) fn invalid(reason: impl Into<String>) -> ServiceError {
    ServiceError::Invalid {
        reason: reason.into(),
    }
}

pub(crate) fn internal(error: &(dyn std::error::Error + 'static)) -> ServiceError {
    let diagnostic_id = Uuid::now_v7().to_string();
    tracing::error!(%diagnostic_id, error, "operation failed");
    ServiceError::Internal { diagnostic_id }
}

pub(crate) fn storage(entity: &str) -> impl Fn(StorageError) -> ServiceError + '_ {
    move |error| match error {
        StorageError::NotFound => ServiceError::NotFound {
            entity: entity.into(),
        },
        StorageError::Stale(revision) => ServiceError::Conflict {
            current_revision: revision.0,
        },
        StorageError::DiskFull => invalid(error.to_string()),
        other => internal(&other),
    }
}

fn used(timeline: &Timeline) -> HashSet<AssetId> {
    let nested = timeline.sequences().iter().map(Sequence::tracks);
    let scopes = std::iter::once(timeline.tracks()).chain(nested);
    let clips = scopes.flatten().flat_map(|track| &track.clips);
    clips
        .filter_map(|clip| match clip.content {
            Content::Asset { asset_id, .. } => Some(asset_id),
            _ => None,
        })
        .collect()
}

pub(crate) fn written(error: MediaError, request: &ExportRequest) -> ServiceError {
    let used = used(&request.timeline);
    let assets = request.assets.values();
    media_of(error, assets.filter(|asset| used.contains(&asset.id)))
}

pub(crate) fn media_of<'a>(
    error: MediaError,
    assets: impl IntoIterator<Item = &'a Asset>,
) -> ServiceError {
    let lost = |asset: &&Asset| !asset.path.is_file();
    match (&error, assets.into_iter().find(lost)) {
        (MediaError::Failed { .. }, Some(asset)) => {
            let name = asset.path.file_name().unwrap_or_default();
            invalid(format!("{MISSING_FILE}{}", name.to_string_lossy()))
        }
        _ => media(error),
    }
}

pub(crate) fn media(error: MediaError) -> ServiceError {
    match error {
        MediaError::Cancelled => ServiceError::Cancelled,
        MediaError::NoMicrophone => ServiceError::Unavailable {
            service: "microphone".into(),
            retry_after_ms: None,
        },
        MediaError::NoSpeechModel => ServiceError::Unavailable {
            service: "speech".into(),
            retry_after_ms: None,
        },
        MediaError::Unsupported(reason) => invalid(format!("this file is not supported: {reason}")),
        MediaError::TooLarge | MediaError::DiskFull | MediaError::NoSharedSound(_) => {
            invalid(error.to_string())
        }
        failed @ MediaError::Failed { .. } => internal(&failed),
    }
}

pub(crate) fn edit(error: &EditError) -> ServiceError {
    invalid(error.to_string())
}

pub(crate) fn provider(error: &AiError) -> ServiceError {
    let unavailable = |retry_after_ms| ServiceError::Unavailable {
        service: "assistant".into(),
        retry_after_ms,
    };
    match error {
        AiError::Unauthorized => ServiceError::Unauthorized,
        AiError::UnknownModel => ServiceError::NotFound {
            entity: "model".into(),
        },
        AiError::RateLimited { retry_after_ms } => unavailable(*retry_after_ms),
        AiError::Unavailable => unavailable(None),
        AiError::Timeout => ServiceError::Timeout,
        AiError::Refused | AiError::Incomplete(_) => ServiceError::AssistantFailed {
            reason: error.to_string(),
        },
        AiError::Protocol(_) => internal(&AiError::Protocol("its text is not logged".into())),
    }
}

pub(crate) fn voice_script(voice: VoiceScript) -> VoiceScriptDto {
    VoiceScriptDto {
        script: voice.script,
        directions: voice.directions,
    }
}

pub(crate) fn voice_script_from(voice: VoiceScriptDto) -> VoiceScript {
    VoiceScript {
        script: voice.script,
        directions: voice.directions,
    }
}

pub(crate) fn brief(dto: BriefDto) -> Result<Brief, ServiceError> {
    if dto.text.trim().is_empty() {
        return Err(invalid("the brief is empty"));
    }
    let seconds = |value: u32| TimeCode::from_millis(i64::from(value) * 1000);
    let duration = TimeRange::new(seconds(dto.min_seconds), seconds(dto.max_seconds))
        .map_err(|_| invalid("the minimum duration must be below the maximum"))?;
    Ok(Brief {
        text: dto.text,
        duration,
    })
}

pub(crate) fn profile_from(dto: EditorialProfileDto) -> EditorialProfile {
    EditorialProfile {
        content_types: dto.content_types,
        audiences: dto.audiences,
        goals: dto.goals,
        contexts: dto.contexts,
        tones: dto.tones,
        notes: dto.notes,
    }
}

pub(crate) fn profile_to(profile: EditorialProfile) -> EditorialProfileDto {
    EditorialProfileDto {
        content_types: profile.content_types,
        audiences: profile.audiences,
        goals: profile.goals,
        contexts: profile.contexts,
        tones: profile.tones,
        notes: profile.notes,
    }
}

pub(crate) fn asset(asset: &Asset, analyzed: bool, credit: Option<&Credit>) -> AssetDto {
    AssetDto {
        id: *asset.id.as_uuid(),
        path: asset.path.to_string_lossy().into_owned(),
        duration_ticks: asset.info.duration.map(TimeCode::ticks),
        width: asset.info.width,
        height: asset.info.height,
        has_video: asset.info.kind != MediaKind::Audio,
        has_audio: asset.info.has_audio,
        analyzed,
        available: asset.path.is_file(),
        credit: credit.map(web::credit),
    }
}

fn start_value(property: &Animated) -> f32 {
    property.sample(TimeCode::ZERO)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "speeds are stored as small fractions"
)]
fn speed_percent(clip: &Clip) -> f32 {
    match &clip.content {
        Content::Asset { speed, .. } | Content::Nested { speed, .. } => {
            speed.num() as f32 * 100.0 / speed.den() as f32
        }
        _ => 100.0,
    }
}

pub(crate) fn caption_look(style: &StyleId) -> CaptionLook {
    match style.as_str() {
        "karaoke" => CaptionLook::Karaoke,
        "word" => CaptionLook::Word,
        _ => CaptionLook::Block,
    }
}

pub(crate) fn caption_style(look: CaptionLook) -> StyleId {
    StyleId::new(match look {
        CaptionLook::Block => "block",
        CaptionLook::Karaoke => "karaoke",
        CaptionLook::Word => "word",
    })
}

pub(crate) fn habit(habit: &Habit) -> HabitDto {
    match habit {
        Habit::CaptionStyle(style) => HabitDto::CaptionStyle(caption_look(style)),
        Habit::NoCaptions => HabitDto::NoCaptions,
        Habit::NoTitles => HabitDto::NoTitles,
        Habit::Spelling { heard, written } => HabitDto::Spelling {
            heard: heard.clone(),
            written: written.clone(),
        },
        Habit::Transition(kind) => HabitDto::Transition(transition_style(*kind)),
    }
}

pub(crate) fn preference(preference: &Preference, ratings: &Ratings) -> PreferenceDto {
    PreferenceDto {
        habit: habit(&preference.habit),
        seen: preference.times(ratings),
        needed: EXPORTS_TO_LEARN,
        active: preference.is_active(ratings),
    }
}

fn keyframes(clip: &Clip) -> Vec<KeyframeDto> {
    let transform = &clip.transform;
    let look = [
        (LookProperty::X, &transform.x),
        (LookProperty::Y, &transform.y),
        (LookProperty::Scale, &transform.scale),
        (LookProperty::Rotation, &transform.rotation),
        (LookProperty::Opacity, &transform.opacity),
    ];
    let masked = clip.mask.iter().flat_map(|mask| {
        [
            (LookProperty::MaskX, &mask.x),
            (LookProperty::MaskY, &mask.y),
            (LookProperty::MaskWidth, &mask.width),
            (LookProperty::MaskHeight, &mask.height),
        ]
    });
    let mut found = Vec::new();
    for (property, animated) in look
        .into_iter()
        .chain(masked)
        .chain(effects::animated_values(clip))
    {
        if let Animated::Keyframes(frames) = animated {
            found.extend(frames.iter().map(|frame| KeyframeDto {
                property,
                at_ticks: frame.at.ticks(),
                value: frame.value,
                curve: effects::curve(frame.easing),
            }));
        }
    }
    found
}

pub(crate) fn mask(mask: &domain::Mask) -> MaskDto {
    MaskDto {
        shape: match mask.shape {
            MaskShape::Rectangle => MaskShapeDto::Rectangle,
            MaskShape::Ellipse => MaskShapeDto::Ellipse,
        },
        x: start_value(&mask.x),
        y: start_value(&mask.y),
        width: start_value(&mask.width),
        height: start_value(&mask.height),
        feather: mask.feather,
        inverted: mask.inverted,
    }
}

fn kind(content: &Content) -> ClipKind {
    match content {
        Content::Asset {
            asset_id,
            source_start,
            ..
        } => ClipKind::Asset {
            asset_id: *asset_id.as_uuid(),
            source_start_ticks: source_start.ticks(),
        },
        Content::Title { title } => ClipKind::Title {
            text: title.text.clone(),
        },
        Content::Adjustment => ClipKind::Adjustment,
        Content::Caption { words, style } => ClipKind::Caption {
            style: caption_look(style),
            text: words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        },
        Content::Nested {
            sequence,
            source_start,
            ..
        } => ClipKind::Nested {
            sequence: *sequence.as_uuid(),
            source_start_ticks: source_start.ticks(),
        },
        Content::Shape { shape } => ClipKind::Shape {
            shape: graphics::shape(shape),
        },
    }
}

fn clip(timeline: &Timeline, clip: &Clip) -> ClipDto {
    ClipDto {
        id: *clip.id.as_uuid(),
        start_ticks: clip.start.ticks(),
        duration_ticks: clip.duration.ticks(),
        kind: kind(&clip.content),
        link_id: clip.link.map(|link| *link.as_uuid()),
        disabled: clip.disabled,
        speed_percent: speed_percent(clip),
        look: LookDto {
            x: start_value(&clip.transform.x),
            y: start_value(&clip.transform.y),
            scale: start_value(&clip.transform.scale),
            rotation_degrees: start_value(&clip.transform.rotation),
            opacity: start_value(&clip.transform.opacity),
        },
        color: ColorDto {
            exposure: clip.color.exposure,
            contrast: clip.color.contrast,
            saturation: clip.color.saturation,
            temperature: clip.color.temperature,
            shadows: clip.color.shadows,
            highlights: clip.color.highlights,
            vignette: clip.color.vignette,
            pixelate: clip.color.pixelate,
            key: match clip.color.key {
                KeyScreen::None => KeyDto::None,
                KeyScreen::Green => KeyDto::Green,
                KeyScreen::Blue => KeyDto::Blue,
            },
            key_strength: clip.color.key_strength,
            shadow_tint: clip.color.shadow_tint,
            midtone_tint: clip.color.midtone_tint,
            highlight_tint: clip.color.highlight_tint,
            curve: clip.color.curve,
        },
        lut: clip.lut.as_ref().map(|lut| LutDto {
            path: lut.path.clone(),
            strength: lut.strength,
        }),
        mask: clip.mask.as_ref().map(mask),
        volume: VolumeDto {
            gain_db: start_value(&clip.sound.gain_db),
            fade_in_ticks: clip.sound.fade_in.ticks(),
            fade_out_ticks: clip.sound.fade_out.ticks(),
            duck_db: clip.sound.duck_db,
            clean_voice: clip.sound.clean_voice,
            effects: sound::effects(&clip.sound.effects),
        },
        transition: clip.transition_in.map(|transition| TransitionDto {
            style: transition_style(transition.kind),
            duration_ticks: transition.duration.ticks(),
            curve: effects::curve(transition.easing),
        }),
        keyframes: keyframes(clip),
        effects: effects::effects(clip),
        blend: effects::blend(clip.blend),
        details: montage::details(timeline, clip),
        color_steps: colors::steps(clip),
        camera: colors::camera(clip.camera),
        graphic: graphics::graphic(&clip.graphic),
    }
}

fn track(timeline: &Timeline, track: &Track) -> TrackDto {
    TrackDto {
        id: *track.id.as_uuid(),
        kind: match track.kind {
            TrackKind::Video => TrackType::Video,
            TrackKind::Audio => TrackType::Audio,
            TrackKind::Caption => TrackType::Caption,
        },
        name: track.name.clone(),
        locked: track.state.locked,
        muted: track.state.muted,
        solo: track.state.solo,
        hidden: track.state.hidden,
        gain_db: track.state.gain_db,
        effects: sound::effects(&track.state.effects),
        clips: track.clips.iter().map(|own| clip(timeline, own)).collect(),
    }
}

pub(crate) fn text_style(style: &TextStyle) -> TextStyleDto {
    TextStyleDto {
        fill: style.fill,
        accent: style.accent,
        size: style.size,
        caption_height: style.caption_height,
        font: style.font.as_ref().map(brand::file),
        outline: style.outline,
        outline_width: style.outline_width,
        shadow: style.shadow.map(graphics::shadow),
        background: style.background.map(graphics::backdrop),
        align: graphics::align(style.align),
        letter_spacing: style.letter_spacing,
        line_spacing: style.line_spacing,
        rest_size: style.rest_size,
        line_letters: style.line_letters,
        caption_lines: style.caption_lines,
    }
}

pub(crate) fn text_style_from(style: TextStyleDto) -> TextStyle {
    TextStyle {
        fill: style.fill,
        accent: style.accent,
        size: style.size,
        caption_height: style.caption_height,
        font: style.font.map(brand::file_from),
        outline: style.outline,
        outline_width: style.outline_width,
        shadow: style.shadow.map(graphics::shadow_from),
        background: style.background.map(graphics::backdrop_from),
        align: graphics::align_from(style.align),
        letter_spacing: style.letter_spacing,
        line_spacing: style.line_spacing,
        rest_size: style.rest_size,
        line_letters: style.line_letters,
        caption_lines: style.caption_lines,
    }
}

fn marker(marker: &Marker) -> MarkerDto {
    MarkerDto {
        id: *marker.id.as_uuid(),
        at_ticks: marker.at.ticks(),
        label: marker.label.clone(),
        note: marker.note.clone(),
        tint: marker.tint.map(montage::tint_to),
    }
}

pub(crate) fn timeline(project: ProjectId, history: &History) -> TimelineDto {
    TimelineDto {
        project_id: *project.as_uuid(),
        revision: history.revision().0,
        can_undo: history.can_undo(),
        can_redo: history.can_redo(),
        ..montage_of(history.timeline())
    }
}

pub(crate) fn montage_of(timeline: &Timeline) -> TimelineDto {
    TimelineDto {
        project_id: Uuid::nil(),
        revision: 0,
        width: timeline.canvas().width,
        height: timeline.canvas().height,
        duration_ticks: timeline.duration().ticks(),
        tracks: timeline
            .tracks()
            .iter()
            .map(|own| track(timeline, own))
            .collect(),
        can_undo: false,
        can_redo: false,
        text_style: text_style(timeline.text_style()),
        frame_ticks: timeline.canvas().frame_rate.frame_duration().ticks(),
        markers: timeline.markers().iter().map(marker).collect(),
        nested: timeline
            .sequences()
            .iter()
            .map(|sequence| NestedDto {
                id: *sequence.id().as_uuid(),
                duration_ticks: sequence.duration().ticks(),
                tracks: sequence
                    .tracks()
                    .iter()
                    .map(|own| track(timeline, own))
                    .collect(),
                markers: sequence.markers().iter().map(marker).collect(),
            })
            .collect(),
        is_branded: timeline.is_branded(),
        has_brand_clips: timeline.clips().any(|(_, clip)| clip.brand.is_some()),
        missing_font: None,
    }
}

pub(crate) const fn connection_from(dto: AiConnectionDto) -> Connection {
    match dto {
        AiConnectionDto::Local => Connection::Local,
        AiConnectionDto::ClaudePlan => Connection::ClaudePlan,
        AiConnectionDto::ChatGptPlan => Connection::ChatGptPlan,
        AiConnectionDto::ClaudeKey => Connection::ClaudeKey,
    }
}

const fn connection_to(connection: Connection) -> AiConnectionDto {
    match connection {
        Connection::Local => AiConnectionDto::Local,
        Connection::ClaudePlan => AiConnectionDto::ClaudePlan,
        Connection::ChatGptPlan => AiConnectionDto::ChatGptPlan,
        Connection::ClaudeKey => AiConnectionDto::ClaudeKey,
    }
}

pub(crate) fn model_from(dto: &AiModelDto) -> Result<ModelChoice, ServiceError> {
    let model = dto.model.trim();
    let plain = |symbol: char| symbol.is_ascii_alphanumeric() || "-_.:/[]".contains(symbol);
    if model.is_empty() || model.starts_with('-') || !model.chars().all(plain) {
        return Err(invalid("the model name is not valid"));
    }
    Ok(ModelChoice {
        connection: connection_from(dto.connection),
        model: model.into(),
    })
}

pub(crate) fn ai_choices(dto: &AiSettingsDto) -> Result<AiChoices, ServiceError> {
    Ok(AiChoices {
        drafts: dto.drafts.as_ref().map(model_from).transpose()?,
        changes: dto.changes.as_ref().map(model_from).transpose()?,
        posts: dto.posts.as_ref().map(model_from).transpose()?,
    })
}

pub(crate) fn ai_settings(choices: AiChoices) -> AiSettingsDto {
    let model = |choice: ModelChoice| AiModelDto {
        connection: connection_to(choice.connection),
        model: choice.model,
    };
    AiSettingsDto {
        drafts: choices.drafts.map(model),
        changes: choices.changes.map(model),
        posts: choices.posts.map(model),
    }
}
