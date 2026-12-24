use contracts::{
    AssetDto, BriefDto, ClipDto, ClipKind, ColorDto, EditorialProfileDto, LookDto, MarkerDto,
    ServiceError, TimelineDto, TrackDto, TrackType, TransitionDto, TransitionStyle, VolumeDto,
};
use domain::{
    AiError, Animated, Asset, Brief, Clip, Content, EditError, EditorialProfile, History,
    MediaError, MediaKind, ProjectId, StorageError, TimeCode, TimeRange, Track, TrackKind,
    TransitionKind,
};
use uuid::Uuid;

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
        other => internal(&other),
    }
}

pub(crate) fn media(error: MediaError) -> ServiceError {
    match error {
        MediaError::Cancelled => ServiceError::Cancelled,
        MediaError::Unsupported(reason) => invalid(format!("this file is not supported: {reason}")),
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
        AiError::RateLimited { retry_after_ms } => unavailable(*retry_after_ms),
        AiError::Unavailable => unavailable(None),
        AiError::Timeout => ServiceError::Timeout,
        AiError::Refused | AiError::Incomplete(_) => ServiceError::AssistantFailed {
            reason: error.to_string(),
        },
        AiError::Protocol(_) => internal(error),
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
        role: dto.role,
        purposes: dto.purposes,
        audience: dto.audience,
        tone: dto.tone,
        language: dto.language,
        caption_style: dto.caption_style,
        pace: dto.pace,
        calls_to_action: dto.calls_to_action,
    }
}

pub(crate) fn profile_to(profile: EditorialProfile) -> EditorialProfileDto {
    EditorialProfileDto {
        role: profile.role,
        purposes: profile.purposes,
        audience: profile.audience,
        tone: profile.tone,
        language: profile.language,
        caption_style: profile.caption_style,
        pace: profile.pace,
        calls_to_action: profile.calls_to_action,
    }
}

pub(crate) fn asset(asset: &Asset, analyzed: bool) -> AssetDto {
    AssetDto {
        id: *asset.id.as_uuid(),
        path: asset.path.to_string_lossy().into_owned(),
        duration_ticks: asset.info.duration.map(TimeCode::ticks),
        width: asset.info.width,
        height: asset.info.height,
        has_video: asset.info.kind != MediaKind::Audio,
        has_audio: asset.info.has_audio,
        analyzed,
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
        Content::Asset { speed, .. } => speed.num() as f32 * 100.0 / speed.den() as f32,
        _ => 100.0,
    }
}

fn clip(clip: &Clip) -> ClipDto {
    let kind = match &clip.content {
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
        Content::Caption { words, .. } => ClipKind::Caption {
            text: words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        },
    };
    ClipDto {
        id: *clip.id.as_uuid(),
        start_ticks: clip.start.ticks(),
        duration_ticks: clip.duration.ticks(),
        kind,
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
        },
        volume: VolumeDto {
            gain_db: start_value(&clip.sound.gain_db),
            fade_in_ticks: clip.sound.fade_in.ticks(),
            fade_out_ticks: clip.sound.fade_out.ticks(),
        },
        transition: clip.transition_in.map(|transition| TransitionDto {
            style: match transition.kind {
                TransitionKind::Dissolve => TransitionStyle::Dissolve,
                TransitionKind::FadeThroughBlack => TransitionStyle::FadeThroughBlack,
                TransitionKind::SlideLeft => TransitionStyle::SlideLeft,
            },
            duration_ticks: transition.duration.ticks(),
        }),
    }
}

fn track(track: &Track) -> TrackDto {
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
        clips: track.clips.iter().map(clip).collect(),
    }
}

pub(crate) fn timeline(project: ProjectId, history: &History) -> TimelineDto {
    let timeline = history.timeline();
    TimelineDto {
        project_id: *project.as_uuid(),
        revision: history.revision().0,
        width: timeline.canvas().width,
        height: timeline.canvas().height,
        duration_ticks: timeline.duration().ticks(),
        tracks: timeline.tracks().iter().map(track).collect(),
        can_undo: history.can_undo(),
        can_redo: history.can_redo(),
        frame_ticks: timeline.canvas().frame_rate.frame_duration().ticks(),
        markers: timeline
            .markers()
            .iter()
            .map(|marker| MarkerDto {
                id: *marker.id.as_uuid(),
                at_ticks: marker.at.ticks(),
                label: marker.label.clone(),
            })
            .collect(),
    }
}
