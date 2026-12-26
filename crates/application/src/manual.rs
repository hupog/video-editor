use crate::branding;
use crate::captioning;
use crate::captions;
use crate::colors;
use crate::effects::{self, easing, transition_kind};
use crate::facade::catalog;
use crate::formats;
use crate::framing::{Shown, follow, reframed};
use crate::graphics;
use crate::mapping::{self, edit, internal, invalid, media};
use crate::masking;
use crate::montage;
use crate::moves;
use crate::multicam;
use crate::narration::{captions_over, voice_clips};
use crate::steadying;
use crate::stickers;
use contracts::{
    ClipEdge, ColorDto, FormatDto, KeyDto, KeyframeDto, LookDto, LookProperty, PlaceMode, Result,
    ServiceError, TimelineCommandDto, TrackType, TransitionDto, TrimStyle, VolumeDto,
};
use domain::{
    Animated, Asset, AssetCatalog, AssetId, CancelFlag, Canvas, Clip, ClipId, ColorAdjust, Content,
    Edge, EditCommand, EditError, FaceFinder, GroupId, KeyScreen, Keyframe, LinkId, Lut, Marker,
    MarkerId, Placement, SequenceId, Sound, Speed, StyleId, TimeCode, Timeline, Title, Track,
    TrackId, TrackKind, TrackState, Transcript, Transform, Transition, TrimMode, Word,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use uuid::Uuid;

pub(crate) type Transcripts = HashMap<AssetId, Transcript>;

const PERCENT: u32 = 100;
const CROPPED: f32 = 1.3;
const FACE_STEP: TimeCode = TimeCode::from_millis(125);
const FACE_LIMIT: i64 = 600;
const USUAL_RATES: RangeInclusive<u32> = 1..=240;
const PIECE_JOINT: TimeCode = TimeCode::from_millis(1);
const STILL: TimeCode = TimeCode::from_millis(5000);

fn ids(clips: Vec<Uuid>) -> Vec<ClipId> {
    clips.into_iter().map(ClipId::from_uuid).collect()
}

const fn time(ticks: i64) -> TimeCode {
    TimeCode::from_ticks(ticks)
}

const fn placement(mode: PlaceMode) -> Placement {
    match mode {
        PlaceMode::Insert => Placement::Insert,
        PlaceMode::Overwrite => Placement::Overwrite,
    }
}

pub(crate) fn find(timeline: &Timeline, id: Uuid) -> Result<(&Track, &Clip)> {
    let id = ClipId::from_uuid(id);
    timeline
        .clip(id)
        .ok_or_else(|| edit(&EditError::UnknownClip(id)))
}

pub(crate) fn commands(
    request: TimelineCommandDto,
    timeline: &Timeline,
    assets: &[Asset],
    transcripts: &Transcripts,
) -> Result<Vec<EditCommand>> {
    match request {
        TimelineCommandDto::InNested { sequence, commands } => {
            inside(sequence, commands, timeline, assets, transcripts)
        }
        TimelineCommandDto::Montage { edit } => {
            montage::commands(edit, timeline, assets, transcripts)
        }
        TimelineCommandDto::PlaceSticker {
            asset,
            at_ticks,
            duration_ticks,
        } => {
            let range = (time(at_ticks), time(duration_ticks));
            stickers::placed(timeline, assets, asset, range)
        }
        own if graphics::owns(&own) => graphics::commands(own, timeline),
        own if captioning::owns(&own) => captioning::commands(own, timeline),
        other => own_commands(other, timeline, assets, transcripts),
    }
}

fn own_commands(
    request: TimelineCommandDto,
    timeline: &Timeline,
    assets: &[Asset],
    transcripts: &Transcripts,
) -> Result<Vec<EditCommand>> {
    let single = match request {
        TimelineCommandDto::PlaceAsset {
            asset,
            source_start_ticks,
            duration_ticks,
            track,
            at_ticks,
            mode,
        } => {
            let asset = assets
                .iter()
                .find(|candidate| *candidate.id.as_uuid() == asset)
                .ok_or_else(|| invalid("unknown media"))?;
            let mut commands = place_asset(
                timeline,
                asset,
                (time(source_start_ticks), time(duration_ticks)),
                track.map(TrackId::from_uuid),
                time(at_ticks),
                placement(mode),
            );
            let captions = placed_captions(timeline, &commands, transcripts);
            commands.extend(captions);
            return Ok(commands);
        }
        TimelineCommandDto::CreateCaptions => return create_captions(timeline, transcripts),
        TimelineCommandDto::PlaceTitle {
            text,
            at_ticks,
            duration_ticks,
        } => {
            return Ok(place_above(
                timeline,
                title(text),
                (time(at_ticks), time(duration_ticks)),
            ));
        }
        TimelineCommandDto::PlaceAdjustment {
            at_ticks,
            duration_ticks,
        } => {
            return Ok(place_above(
                timeline,
                Content::Adjustment,
                (time(at_ticks), time(duration_ticks)),
            ));
        }
        TimelineCommandDto::PasteClips {
            content,
            at_ticks,
            mode,
        } => return paste(timeline, &content, time(at_ticks), placement(mode)),
        TimelineCommandDto::SetCaptionLook { clip, look } => EditCommand::SetCaptionStyle {
            track: find(timeline, clip)?.0.id,
            style: mapping::caption_style(look),
        },
        TimelineCommandDto::SetTextStyle { style } => EditCommand::SetTextStyle {
            style: mapping::text_style_from(style),
        },
        whole @ (TimelineCommandDto::UseTextTemplate { .. }
        | TimelineCommandDto::SetFormat { .. }
        | TimelineCommandDto::SetCanvas { .. }) => return Ok(on_whole(whole, timeline, assets)),
        TimelineCommandDto::SetKeyframe { clip, keyframe } => {
            set_keyframe(find(timeline, clip)?.1, keyframe)?
        }
        TimelineCommandDto::RemoveKeyframe {
            clip,
            property,
            at_ticks,
        } => animate(find(timeline, clip)?.1, property, |animated| {
            animated.without_keyframe(time(at_ticks))
        })?,
        TimelineCommandDto::SetText { clip, text } => set_text(find(timeline, clip)?.1, &text)?,
        TimelineCommandDto::SetSpeed { clip, percent } => EditCommand::SetSpeed {
            clip: ClipId::from_uuid(clip),
            speed: speed(percent)?,
            ripple: true,
        },
        TimelineCommandDto::SwitchAngle { track, at_ticks } => {
            return multicam::switch(timeline, assets, track, time(at_ticks));
        }
        request @ (TimelineCommandDto::SetLook { .. }
        | TimelineCommandDto::SetMask { .. }
        | TimelineCommandDto::HoldMask { .. }
        | TimelineCommandDto::ChangeEffects { .. }
        | TimelineCommandDto::ChangeColor { .. }
        | TimelineCommandDto::SetBlend { .. }
        | TimelineCommandDto::SetSteadiness { .. }
        | TimelineCommandDto::ApplyMove { .. }) => {
            return picture(request, timeline, assets);
        }
        other => simple(other),
    };
    Ok(vec![single])
}

fn on_whole(
    request: TimelineCommandDto,
    timeline: &Timeline,
    assets: &[Asset],
) -> Vec<EditCommand> {
    match request {
        TimelineCommandDto::UseTextTemplate { style, captions } => branding::text_template(
            timeline,
            mapping::text_style_from(style),
            &mapping::caption_style(captions),
        ),
        TimelineCommandDto::SetFormat { format } => change_format(timeline, assets, format),
        TimelineCommandDto::SetCanvas {
            width,
            height,
            frame_rate,
        } => {
            let current = timeline.canvas();
            let canvas = Canvas {
                frame_rate: frame_rate.map_or(current.frame_rate, formats::frame_rate),
                ..current.with_size(width, height)
            };
            change_canvas(timeline, assets, canvas)
        }
        other => unreachable!("{other:?} does not change the whole video"),
    }
}

fn picture(
    request: TimelineCommandDto,
    timeline: &Timeline,
    assets: &[Asset],
) -> Result<Vec<EditCommand>> {
    let single = match request {
        TimelineCommandDto::SetLook { clip, look } => {
            let (_, found) = find(timeline, clip)?;
            EditCommand::SetTransform {
                clip: found.id,
                transform: transform(&found.transform, &look),
            }
        }
        TimelineCommandDto::SetMask { clip, mask } => {
            masking::changed(find(timeline, clip)?.1, mask)
        }
        TimelineCommandDto::HoldMask { clip, at_ticks } => {
            masking::held(timeline, clip, time(at_ticks))?
        }
        TimelineCommandDto::ChangeEffects { clip, change } => {
            return effects::changed(find(timeline, clip)?.1, change);
        }
        TimelineCommandDto::ChangeColor { clips, change } => {
            return colors::changed(timeline, &clips, &change);
        }
        TimelineCommandDto::SetBlend { clip, blend } => effects::blended(clip, blend),
        TimelineCommandDto::ApplyMove {
            clip,
            style,
            at_ticks,
        } => {
            let (_, found) = find(timeline, clip)?;
            moves::applied(timeline, found, assets, style, time(at_ticks))
        }
        TimelineCommandDto::SetSteadiness {
            clip,
            strength_percent,
        } => steadying::changed(timeline, clip, strength_percent)?,
        _ => return Err(edit(&EditError::NotApplicable)),
    };
    Ok(vec![single])
}

fn inside(
    sequence: Uuid,
    requests: Vec<TimelineCommandDto>,
    timeline: &Timeline,
    assets: &[Asset],
    transcripts: &Transcripts,
) -> Result<Vec<EditCommand>> {
    let sequence = SequenceId::from_uuid(sequence);
    let known = catalog(assets);
    let mut draft = timeline.clone();
    let mut planned = Vec::new();
    for request in requests {
        let next = match request {
            TimelineCommandDto::InNested { .. } => return Err(edit(&EditError::NotApplicable)),
            whole @ (TimelineCommandDto::SetFormat { .. }
            | TimelineCommandDto::SetCanvas { .. }) => on_whole(whole, &draft, assets),
            other => {
                let shown = draft
                    .opened(sequence)
                    .ok_or_else(|| edit(&EditError::UnknownSequence(sequence)))?;
                let next = commands(other, &shown, assets, transcripts)?;
                EditCommand::inside(Some(sequence), next)
            }
        };
        draft = domain::apply(&draft, &next, &known).map_err(|error| edit(&error))?;
        planned.extend(next);
    }
    Ok(planned)
}

fn simple(request: TimelineCommandDto) -> EditCommand {
    match request {
        TimelineCommandDto::RemoveClips { clips, ripple } => EditCommand::RemoveClips {
            clips: ids(clips),
            ripple,
        },
        TimelineCommandDto::Split { clip, at_ticks } => EditCommand::Split {
            clip: ClipId::from_uuid(clip),
            at: time(at_ticks),
        },
        TimelineCommandDto::SplitAll { at_ticks } => EditCommand::SplitAll { at: time(at_ticks) },
        TimelineCommandDto::Trim {
            clip,
            edge,
            delta_ticks,
            style,
        } => EditCommand::Trim {
            clip: ClipId::from_uuid(clip),
            edge: match edge {
                ClipEdge::Start => Edge::Start,
                ClipEdge::End => Edge::End,
            },
            delta: time(delta_ticks),
            mode: match style {
                TrimStyle::Normal => TrimMode::Normal,
                TrimStyle::Ripple => TrimMode::Ripple,
                TrimStyle::Roll => TrimMode::Roll,
            },
        },
        TimelineCommandDto::Move {
            clips,
            delta_ticks,
            track,
            mode,
        } => EditCommand::Move {
            clips: ids(clips),
            delta: time(delta_ticks),
            track: track.map(TrackId::from_uuid),
            placement: placement(mode),
        },
        TimelineCommandDto::Slip { clip, delta_ticks } => EditCommand::Slip {
            clip: ClipId::from_uuid(clip),
            delta: time(delta_ticks),
        },
        TimelineCommandDto::Slide { clip, delta_ticks } => EditCommand::Slide {
            clip: ClipId::from_uuid(clip),
            delta: time(delta_ticks),
        },
        TimelineCommandDto::CloseGap { track, at_ticks } => EditCommand::CloseGap {
            track: TrackId::from_uuid(track),
            at: time(at_ticks),
        },
        TimelineCommandDto::SetDisabled { clips, disabled } => EditCommand::SetDisabled {
            clips: ids(clips),
            disabled,
        },
        TimelineCommandDto::Link { clips } => EditCommand::SetLink {
            clips: ids(clips),
            link: Some(LinkId::generate()),
        },
        TimelineCommandDto::Unlink { clips } => EditCommand::SetLink {
            clips: ids(clips),
            link: None,
        },
        TimelineCommandDto::Nest { clips } => EditCommand::Nest {
            clips: ids(clips),
            sequence: SequenceId::generate(),
        },
        TimelineCommandDto::Unnest { clip } => EditCommand::Unnest {
            clip: ClipId::from_uuid(clip),
        },
        other => property(other),
    }
}

fn property(request: TimelineCommandDto) -> EditCommand {
    match request {
        TimelineCommandDto::SetColor { clip, color } => EditCommand::SetColor {
            clip: ClipId::from_uuid(clip),
            color: adjust(color),
        },
        TimelineCommandDto::SetLut { clip, lut } => EditCommand::SetLut {
            clip: ClipId::from_uuid(clip),
            lut: lut.map(|lut| Lut {
                path: lut.path,
                strength: lut.strength,
            }),
        },
        TimelineCommandDto::SetVolume { clip, volume } => EditCommand::SetSound {
            clip: ClipId::from_uuid(clip),
            sound: sound(volume),
        },
        TimelineCommandDto::SetTransition { clip, transition } => EditCommand::SetTransition {
            clip: ClipId::from_uuid(clip),
            transition: transition.map(transition_of),
        },
        TimelineCommandDto::AddTrack { kind } => {
            let kind = match kind {
                TrackType::Video => TrackKind::Video,
                TrackType::Audio => TrackKind::Audio,
                TrackType::Caption => TrackKind::Caption,
            };
            add_track(TrackId::generate(), kind, track_name(kind))
        }
        TimelineCommandDto::RemoveTrack { track } => EditCommand::RemoveTrack {
            id: TrackId::from_uuid(track),
        },
        TimelineCommandDto::SetTrack {
            track,
            locked,
            muted,
            solo,
            hidden,
            gain_db,
            effects,
        } => EditCommand::SetTrackState {
            id: TrackId::from_uuid(track),
            state: TrackState {
                locked,
                muted,
                solo,
                hidden,
                gain_db,
                effects: mapping::sound::effects_from(&effects),
            },
        },
        TimelineCommandDto::AddMarker { at_ticks, label } => EditCommand::AddMarker {
            marker: Marker {
                id: MarkerId::generate(),
                at: time(at_ticks),
                label,
                note: String::new(),
                tint: None,
            },
        },
        TimelineCommandDto::RemoveMarker { marker } => EditCommand::RemoveMarker {
            id: MarkerId::from_uuid(marker),
        },
        other => unreachable!("{other:?} is handled before"),
    }
}

pub(crate) fn add_track(id: TrackId, kind: TrackKind, name: &str) -> EditCommand {
    EditCommand::AddTrack {
        id,
        kind,
        name: name.into(),
        index: usize::MAX,
    }
}

fn first_track(timeline: &Timeline, kind: TrackKind) -> Option<TrackId> {
    timeline
        .tracks()
        .iter()
        .find(|track| track.kind == kind && !track.state.locked)
        .map(|track| track.id)
}

pub(crate) const FULL_VIEW: u32 = 1920;
pub(crate) const LIGHT_VIEW: u32 = 1280;

pub(crate) fn source_timeline(asset: &Asset, largest: u32) -> Result<Timeline> {
    let vertical = Canvas::VERTICAL;
    let quarter = asset.info.rotation_degrees.rem_euclid(180) != 0;
    let (width, height) = if quarter {
        (asset.info.height, asset.info.width)
    } else {
        (asset.info.width, asset.info.height)
    };
    let longest = u64::from(width.max(height).max(1));
    let limit = u64::from(largest).min(longest);
    let scaled = |side: u32| {
        let side = u64::from(side) * limit / longest;
        u32::try_from(side / 2 * 2).unwrap_or(2).max(2)
    };
    let canvas = if width == 0 || height == 0 {
        vertical
    } else {
        Canvas {
            width: scaled(width),
            height: scaled(height),
            frame_rate: asset
                .info
                .frame_rate
                .filter(|rate| USUAL_RATES.contains(&(rate.num() / rate.den())))
                .unwrap_or(vertical.frame_rate),
        }
    };
    let empty = Timeline::new(SequenceId::generate(), canvas)
        .map_err(|error| invalid(error.to_string()))?;
    let duration = asset.info.duration.unwrap_or(STILL);
    let commands = place_asset(
        &empty,
        asset,
        (TimeCode::ZERO, duration),
        None,
        TimeCode::ZERO,
        Placement::Strict,
    );
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    domain::apply(&empty, &commands, &catalog).map_err(|error| edit(&error))
}

pub(crate) fn place_asset(
    timeline: &Timeline,
    asset: &Asset,
    (source_start, duration): (TimeCode, TimeCode),
    track: Option<TrackId>,
    at: TimeCode,
    placement: Placement,
) -> Vec<EditCommand> {
    let mut commands = Vec::new();
    let mut destination = |kind, name| {
        let wanted = track
            .and_then(|id| timeline.track(id))
            .filter(|track| track.kind == kind)
            .map(|track| track.id);
        wanted
            .or_else(|| first_track(timeline, kind))
            .unwrap_or_else(|| {
                let id = TrackId::generate();
                commands.push(add_track(id, kind, name));
                id
            })
    };
    let facts = asset.facts();
    let link = (facts.has_video && facts.has_audio).then(LinkId::generate);
    let clip = |id: AssetId| {
        let content = Content::Asset {
            asset_id: id,
            source_start,
            speed: Speed::NORMAL,
        };
        let mut clip = Clip::new(ClipId::generate(), at, duration, content);
        clip.link = link;
        clip
    };
    let mut clips = Vec::new();
    if facts.has_video {
        clips.push((destination(TrackKind::Video, "V1"), clip(asset.id)));
    }
    if facts.has_audio {
        clips.push((destination(TrackKind::Audio, "A1"), clip(asset.id)));
    }
    commands.push(EditCommand::AddClips { clips, placement });
    commands
}

pub(crate) fn caption_track(timeline: &Timeline) -> Option<&Track> {
    timeline
        .tracks()
        .iter()
        .find(|track| track.kind == TrackKind::Caption && !track.state.locked)
}

pub(crate) fn caption_style(track: Option<&Track>) -> StyleId {
    track
        .and_then(|track| track.clips.first())
        .and_then(|clip| match &clip.content {
            Content::Caption { style, .. } => Some(style.clone()),
            _ => None,
        })
        .unwrap_or_else(|| StyleId::new("block"))
}

pub(crate) fn main_track(timeline: &Timeline) -> Option<&Track> {
    timeline
        .tracks()
        .iter()
        .find(|track| track.kind == TrackKind::Video)
}

pub(crate) fn spoken_captions(
    transcripts: &Transcripts,
    clip: &Clip,
    (style, longest): (&StyleId, usize),
) -> Vec<Clip> {
    let Content::Asset { asset_id, .. } = &clip.content else {
        return Vec::new();
    };
    transcripts
        .get(asset_id)
        .map_or_else(Vec::new, |transcript| {
            captions::for_clip(transcript, clip, (style, longest))
        })
}

fn placed_captions(
    timeline: &Timeline,
    placed: &[EditCommand],
    transcripts: &Transcripts,
) -> Vec<EditCommand> {
    let main = main_track(timeline).map(|track| track.id);
    let added = placed.iter().find_map(|command| match command {
        EditCommand::AddClips { clips, .. } => clips.iter().find(|(id, _)| Some(*id) == main),
        _ => None,
    });
    added.map_or_else(Vec::new, |(_, clip)| {
        captions_under(timeline, clip, transcripts)
    })
}

pub(crate) fn captions_under(
    timeline: &Timeline,
    clip: &Clip,
    transcripts: &Transcripts,
) -> Vec<EditCommand> {
    let Some(track) = caption_track(timeline).filter(|track| !track.clips.is_empty()) else {
        return Vec::new();
    };
    let longest = captions::longest(timeline.text_style());
    let style = caption_style(Some(track));
    let clips = spoken_captions(transcripts, clip, (&style, longest));
    let clips = captions::moving_like(Some(track), clips);
    let clear = EditCommand::ClearCaptions {
        start: clip.start,
        end: clip.end(),
    };
    let add = EditCommand::AddClips {
        clips: clips.into_iter().map(|clip| (track.id, clip)).collect(),
        placement: Placement::Overwrite,
    };
    vec![clear, add]
}

pub(crate) fn caption_destination(timeline: &Timeline, commands: &mut Vec<EditCommand>) -> TrackId {
    caption_track(timeline).map_or_else(
        || {
            let id = TrackId::generate();
            commands.push(add_track(
                id,
                TrackKind::Caption,
                track_name(TrackKind::Caption),
            ));
            id
        },
        |track| track.id,
    )
}

fn create_captions(timeline: &Timeline, transcripts: &Transcripts) -> Result<Vec<EditCommand>> {
    if timeline.clips().next().is_none() {
        return Err(invalid("the timeline is empty"));
    }
    let known = caption_track(timeline);
    let style = caption_style(known);
    let longest = captions::longest(timeline.text_style());
    let main = main_track(timeline).map_or(&[][..], |track| &track.clips);
    let created: Vec<_> = main
        .iter()
        .filter(|clip| !clip.disabled || multicam::is_covered(timeline, clip))
        .flat_map(|clip| spoken_captions(transcripts, clip, (&style, longest)))
        .collect();
    let voices: Vec<_> = voice_clips(timeline)
        .filter(|clip| !clip.disabled)
        .map(|clip| (clip, spoken_captions(transcripts, clip, (&style, longest))))
        .filter(|(_, spoken)| !spoken.is_empty())
        .collect();
    if created.is_empty() && voices.is_empty() {
        return Err(invalid("no speech was found in the main track"));
    }
    let mut commands = Vec::new();
    let id = caption_destination(timeline, &mut commands);
    commands.push(EditCommand::ClearCaptions {
        start: TimeCode::ZERO,
        end: timeline.duration(),
    });
    commands.push(EditCommand::AddClips {
        clips: captions::moving_like(known, created)
            .into_iter()
            .map(|clip| (id, clip))
            .collect(),
        placement: Placement::Overwrite,
    });
    for (voice, spoken) in voices {
        let spoken = captions::moving_like(known, spoken);
        commands.extend(captions_over(id, voice, spoken));
    }
    Ok(commands)
}

pub(crate) fn title(text: String) -> Content {
    Content::Title {
        title: Title {
            text,
            style: StyleId::new("title"),
        },
    }
}

pub(crate) fn place_above(
    timeline: &Timeline,
    content: Content,
    (at, duration): (TimeCode, TimeCode),
) -> Vec<EditCommand> {
    let placed = Clip::new(ClipId::generate(), at, duration, content);
    above(timeline, placed, "Títulos")
}

pub(crate) fn above(timeline: &Timeline, placed: Clip, name: &str) -> Vec<EditCommand> {
    let upper: Vec<_> = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Video && !track.state.locked)
        .skip(1)
        .collect();
    let is_free = |track: &&&Track| {
        track
            .clips
            .iter()
            .all(|clip| clip.end() <= placed.start || clip.start >= placed.end())
    };
    let free = upper
        .iter()
        .rev()
        .take_while(is_free)
        .last()
        .map(|track| track.id);
    let mut commands = Vec::new();
    let track = free.unwrap_or_else(|| {
        let id = TrackId::generate();
        commands.push(add_track(id, TrackKind::Video, name));
        id
    });
    commands.push(EditCommand::AddClips {
        clips: vec![(track, placed)],
        placement: Placement::Strict,
    });
    commands
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Copied {
    pub(crate) track: TrackId,
    pub(crate) kind: TrackKind,
    pub(crate) clip: Clip,
}

pub(crate) fn copy(timeline: &Timeline, clips: &[Uuid]) -> Result<String> {
    let chosen = clips
        .iter()
        .map(|id| find(timeline, *id).map(|(_, clip)| (clip.id, clip.link)))
        .collect::<Result<Vec<_>>>()?;
    let copied: Vec<_> = timeline
        .clips()
        .filter(|(_, clip)| {
            chosen
                .iter()
                .any(|(id, link)| *id == clip.id || link.is_some() && *link == clip.link)
        })
        .map(|(track, clip)| Copied {
            track: track.id,
            kind: track.kind,
            clip: clip.clone(),
        })
        .collect();
    serde_json::to_string(&copied).map_err(|error| internal(&error))
}

fn paste(
    timeline: &Timeline,
    content: &str,
    at: TimeCode,
    placement: Placement,
) -> Result<Vec<EditCommand>> {
    let copied: Vec<Copied> =
        serde_json::from_str(content).map_err(|_| invalid("the clipboard is not valid"))?;
    let first = copied.iter().map(|copied| copied.clip.start).min();
    let first = first.ok_or_else(|| invalid("nothing to paste"))?;
    let mut links = HashMap::new();
    let mut groups = HashMap::new();
    let mut created = HashMap::new();
    let mut commands = Vec::new();
    let mut clips = Vec::with_capacity(copied.len());
    for Copied { track, kind, clip } in copied {
        let same = timeline
            .track(track)
            .filter(|found| found.kind == kind && !found.state.locked)
            .map(|found| found.id);
        let track = same
            .or_else(|| first_track(timeline, kind))
            .unwrap_or_else(|| {
                *created.entry(track).or_insert_with(|| {
                    let id = TrackId::generate();
                    commands.push(add_track(id, kind, track_name(kind)));
                    id
                })
            });
        let link = clip
            .link
            .map(|link| *links.entry(link).or_insert_with(LinkId::generate));
        let group = clip
            .group
            .map(|group| *groups.entry(group).or_insert_with(GroupId::generate));
        let copy = Clip {
            id: ClipId::generate(),
            start: clip.start - first + at,
            link,
            group,
            ..clip
        };
        clips.push((track, copy));
    }
    commands.push(EditCommand::AddClips { clips, placement });
    Ok(commands)
}

const fn track_name(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "V",
        TrackKind::Audio => "A",
        TrackKind::Caption => "Subtítulos",
    }
}

pub(crate) fn updated(property: &Animated, value: f32) -> Animated {
    let shown = property.sample(TimeCode::ZERO);
    if (shown - value).abs() <= f32::EPSILON {
        property.clone()
    } else {
        Animated::Fixed(value)
    }
}

fn transform(current: &Transform, look: &LookDto) -> Transform {
    Transform {
        fit: current.fit,
        x: updated(&current.x, look.x),
        y: updated(&current.y, look.y),
        scale: updated(&current.scale, look.scale),
        rotation: updated(&current.rotation, look.rotation_degrees),
        opacity: updated(&current.opacity, look.opacity),
    }
}

pub(crate) fn upright(asset: &Asset) -> (u32, u32) {
    let (width, height) = (asset.info.width, asset.info.height);
    if asset.info.rotation_degrees.rem_euclid(180) == 0 {
        (width, height)
    } else {
        (height, width)
    }
}

pub(crate) fn change_format(
    timeline: &Timeline,
    assets: &[Asset],
    format: FormatDto,
) -> Vec<EditCommand> {
    let (width, height) = format.size();
    change_canvas(timeline, assets, timeline.canvas().with_size(width, height))
}

pub(crate) fn change_canvas(
    timeline: &Timeline,
    assets: &[Asset],
    canvas: Canvas,
) -> Vec<EditCommand> {
    let size = (canvas.width, canvas.height);
    let set = EditCommand::SetCanvas { canvas };
    if timeline.canvas().with_size(canvas.width, canvas.height) == *timeline.canvas() {
        return vec![set];
    }
    let nested = timeline.sequences().iter().flat_map(|sequence| {
        let shown = timeline.opened(sequence.id());
        let changed = shown.map_or_else(Vec::new, |shown| reframed_clips(&shown, assets, size));
        EditCommand::inside(Some(sequence.id()), changed)
    });
    std::iter::once(set)
        .chain(reframed_clips(timeline, assets, size))
        .chain(nested)
        .collect()
}

fn reframed_clips(timeline: &Timeline, assets: &[Asset], to: (u32, u32)) -> Vec<EditCommand> {
    let canvas = timeline.canvas();
    let from = (canvas.width, canvas.height);
    let changed = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Video)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| {
            if let Content::Shape { shape } = &clip.content {
                let shape = graphics::reframed(shape, from, to)?;
                return Some(EditCommand::SetShape {
                    clip: clip.id,
                    shape,
                });
            }
            let Content::Asset { asset_id, .. } = &clip.content else {
                return None;
            };
            let asset = assets.iter().find(|asset| asset.id == *asset_id)?;
            Some(EditCommand::SetTransform {
                clip: clip.id,
                transform: reframed(&clip.transform, upright(asset), from, to)?,
            })
        });
    changed
        .chain(masking::reframed(timeline, assets, to))
        .collect()
}

pub(crate) fn framed_on_face(
    timeline: &Timeline,
    clip: ClipId,
    assets: &[Asset],
    finder: &dyn FaceFinder,
    cancel: &CancelFlag,
) -> Result<Option<Transform>> {
    let no_picture = || invalid("only video clips can follow a face");
    let (track, found) = find(timeline, *clip.as_uuid())?;
    let Content::Asset { asset_id, .. } = &found.content else {
        return Err(no_picture());
    };
    let asset = assets
        .iter()
        .find(|asset| asset.id == *asset_id && asset.facts().has_video)
        .filter(|_| track.kind == TrackKind::Video)
        .ok_or_else(no_picture)?;
    let step = TimeCode::from_ticks(found.duration.ticks() / FACE_LIMIT).max(FACE_STEP);
    let times: Vec<_> = (0..FACE_LIMIT)
        .map(|index| TimeCode::from_ticks(step.ticks() * index))
        .take_while(|at| *at < found.duration)
        .collect();
    let sources: Vec<_> = times.iter().filter_map(|at| found.source_at(*at)).collect();
    let faces = finder.faces(asset, &sources, cancel).map_err(media)?;
    let faces = steadying::faces_shown(timeline, found, &sources, faces);
    let canvas = (timeline.canvas().width, timeline.canvas().height);
    let scale = found.transform.scale.sample(TimeCode::ZERO);
    let shown = Shown::covering(upright(asset), canvas, scale);
    Ok(follow(&times, &faces, shown).map(|(x, y)| Transform {
        x,
        y,
        ..found.transform.clone()
    }))
}

fn is_placed(transform: &Transform) -> bool {
    let centered = Transform::default();
    transform.x != centered.x || transform.y != centered.y
}

fn pieces(before: &Timeline, after: &Timeline) -> HashSet<ClipId> {
    let mut known = HashSet::new();
    for track in after.tracks() {
        let mut previous: Option<&Clip> = None;
        for clip in &track.clips {
            let goes_on = previous.is_some_and(|previous| {
                known.contains(&previous.id)
                    && previous.end() == clip.start
                    && previous.transform == clip.transform
                    && follows_in_source(previous, clip)
            });
            if goes_on || before.clip(clip.id).is_some() {
                known.insert(clip.id);
            }
            previous = Some(clip);
        }
    }
    known
}

fn follows_in_source(previous: &Clip, clip: &Clip) -> bool {
    let (Content::Asset { asset_id, .. }, Content::Asset { asset_id: next, .. }) =
        (&previous.content, &clip.content)
    else {
        return false;
    };
    let joint = previous
        .source_at(previous.duration)
        .zip(clip.source_at(TimeCode::ZERO))
        .map(|(end, start)| end - start);
    asset_id == next && joint.is_some_and(|gap| gap.max(-gap) <= PIECE_JOINT)
}

pub(crate) fn frame_new_clips(
    before: &Timeline,
    after: &Timeline,
    assets: &[Asset],
    finder: &dyn FaceFinder,
    cancel: &CancelFlag,
) -> Result<Vec<EditCommand>> {
    let canvas = (after.canvas().width, after.canvas().height);
    let mut commands = Vec::new();
    let pictures = after
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Video);
    let pieces = pieces(before, after);
    for clip in pictures.flat_map(|track| &track.clips) {
        let Content::Asset { asset_id, .. } = &clip.content else {
            continue;
        };
        let cropped = assets.iter().any(|asset| {
            asset.id == *asset_id && Shown::covering(upright(asset), canvas, 1.0).width > CROPPED
        });
        if !cropped || pieces.contains(&clip.id) || is_placed(&clip.transform) {
            continue;
        }
        match framed_on_face(after, clip.id, assets, finder, cancel) {
            Ok(Some(transform)) => commands.push(EditCommand::SetTransform {
                clip: clip.id,
                transform,
            }),
            Ok(None) => {}
            Err(ServiceError::Cancelled) => return Err(ServiceError::Cancelled),
            Err(error) => tracing::warn!(%error, "a clip keeps its centered picture"),
        }
    }
    Ok(commands)
}

fn set_keyframe(clip: &Clip, keyframe: KeyframeDto) -> Result<EditCommand> {
    let at = time(keyframe.at_ticks);
    if at < TimeCode::ZERO || at > clip.duration {
        return Err(invalid("the keyframe is outside the clip"));
    }
    let added = Keyframe {
        at,
        value: keyframe.value,
        easing: easing(keyframe.curve),
    };
    animate(clip, keyframe.property, |animated| {
        animated.with_keyframe(added)
    })
}

fn animate(
    clip: &Clip,
    property: LookProperty,
    change: impl FnOnce(&Animated) -> Animated,
) -> Result<EditCommand> {
    let mut transform = clip.transform.clone();
    let animated = match property {
        LookProperty::MaskX
        | LookProperty::MaskY
        | LookProperty::MaskWidth
        | LookProperty::MaskHeight => return masking::animated(clip, property, change),
        LookProperty::Effect(effect, parameter) => {
            return effects::animated(clip, effect, parameter, change);
        }
        LookProperty::X => &mut transform.x,
        LookProperty::Y => &mut transform.y,
        LookProperty::Scale => &mut transform.scale,
        LookProperty::Rotation => &mut transform.rotation,
        LookProperty::Opacity => &mut transform.opacity,
    };
    *animated = change(animated);
    Ok(EditCommand::SetTransform {
        clip: clip.id,
        transform,
    })
}

fn adjust(color: ColorDto) -> ColorAdjust {
    ColorAdjust {
        exposure: color.exposure,
        contrast: color.contrast,
        saturation: color.saturation,
        temperature: color.temperature,
        shadows: color.shadows,
        highlights: color.highlights,
        vignette: color.vignette,
        pixelate: color.pixelate,
        key: match color.key {
            KeyDto::None => KeyScreen::None,
            KeyDto::Green => KeyScreen::Green,
            KeyDto::Blue => KeyScreen::Blue,
        },
        key_strength: color.key_strength,
        shadow_tint: color.shadow_tint,
        midtone_tint: color.midtone_tint,
        highlight_tint: color.highlight_tint,
        curve: color.curve,
    }
}

fn sound(volume: VolumeDto) -> Sound {
    Sound {
        gain_db: Animated::Fixed(volume.gain_db),
        fade_in: time(volume.fade_in_ticks),
        fade_out: time(volume.fade_out_ticks),
        duck_db: volume.duck_db,
        clean_voice: volume.clean_voice,
        effects: mapping::sound::effects_from(&volume.effects),
    }
}

fn transition_of(transition: TransitionDto) -> Transition {
    Transition {
        kind: transition_kind(transition.style),
        duration: time(transition.duration_ticks),
        easing: easing(transition.curve),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked before the conversion"
)]
fn speed(percent: f32) -> Result<Speed> {
    if !(10.0..=1000.0).contains(&percent) {
        return Err(invalid("the speed must be between 10 % and 1000 %"));
    }
    Speed::new(percent.round() as u32, PERCENT).map_err(|error| invalid(error.to_string()))
}

fn set_text(clip: &Clip, text: &str) -> Result<EditCommand> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid("the text is empty"));
    }
    match &clip.content {
        Content::Title { title } => Ok(EditCommand::SetTitle {
            clip: clip.id,
            title: Title {
                text: text.into(),
                style: title.style.clone(),
            },
        }),
        Content::Caption { words, .. } => Ok(EditCommand::SetCaptionWords {
            clip: clip.id,
            words: retimed(words, text, clip.duration),
        }),
        Content::Asset { .. }
        | Content::Adjustment
        | Content::Nested { .. }
        | Content::Shape { .. } => Err(edit(&EditError::NotApplicable)),
    }
}

pub(crate) fn retimed(current: &[Word], text: &str, duration: TimeCode) -> Vec<Word> {
    let written: Vec<_> = text.split_whitespace().collect();
    if written.len() == current.len() {
        return written
            .iter()
            .zip(current)
            .map(|(text, word)| Word {
                text: (*text).into(),
                ..word.clone()
            })
            .collect();
    }
    let count = i64::try_from(written.len()).unwrap_or(1);
    let share = |index: i64| time(duration.ticks() / count * index);
    written
        .iter()
        .zip(0..)
        .map(|(text, index)| Word {
            text: (*text).into(),
            start: share(index),
            end: share(index + 1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{FrameRate, MediaInfo, MediaKind};

    #[test]
    fn a_source_with_an_impossible_frame_rate_is_shown_at_the_usual_one() {
        let shown = |num, den| {
            let asset = Asset {
                id: AssetId::generate(),
                path: "a.mp4".into(),
                content_hash: String::new(),
                info: MediaInfo {
                    kind: MediaKind::Video,
                    duration: Some(TimeCode::from_millis(60_000)),
                    width: 3840,
                    height: 2160,
                    rotation_degrees: 0,
                    frame_rate: Some(FrameRate::new(num, den).unwrap()),
                    has_audio: false,
                    is_hdr: false,
                },
            };
            source_timeline(&asset, LIGHT_VIEW)
                .unwrap()
                .canvas()
                .frame_rate
        };
        assert_eq!(shown(60_000, 1001), FrameRate::new(60_000, 1001).unwrap());
        assert_eq!(shown(1_000_000, 1), FrameRate::FPS_30);
        assert_eq!(shown(1, 1_000_000), FrameRate::FPS_30);
    }
}
