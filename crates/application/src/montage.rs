use crate::effects::{curve, easing, renewed, stacked};
use crate::manual::{Copied, Transcripts, captions_under, find, main_track};
use crate::mapping::{edit, invalid};
use crate::steadying;
use contracts::{AttributeGroup, ClipDetailsDto, MontageDto, RatePointDto, Result, TintDto};
use domain::{
    Asset, AssetFacts, AssetId, Clip, ClipId, ColorStep, ColorStepId, Content, Direction,
    EditCommand, EditError, Graphic, GroupId, Marker, MarkerId, Pace, RatePoint, Speed, TimeCode,
    Timeline, Tint, TrackId, TrackKind,
};
use uuid::Uuid;

const PATH_STEPS: i64 = 64;
const RATES: std::ops::RangeInclusive<f32> = 10.0..=1000.0;

const fn time(ticks: i64) -> TimeCode {
    TimeCode::from_ticks(ticks)
}

fn ids(clips: Vec<Uuid>) -> Vec<ClipId> {
    clips.into_iter().map(ClipId::from_uuid).collect()
}

pub(crate) const fn tint_to(tint: Tint) -> TintDto {
    match tint {
        Tint::Red => TintDto::Red,
        Tint::Orange => TintDto::Orange,
        Tint::Yellow => TintDto::Yellow,
        Tint::Green => TintDto::Green,
        Tint::Teal => TintDto::Teal,
        Tint::Blue => TintDto::Blue,
        Tint::Purple => TintDto::Purple,
        Tint::Pink => TintDto::Pink,
    }
}

const fn tint_from(tint: TintDto) -> Tint {
    match tint {
        TintDto::Red => Tint::Red,
        TintDto::Orange => Tint::Orange,
        TintDto::Yellow => Tint::Yellow,
        TintDto::Green => Tint::Green,
        TintDto::Teal => Tint::Teal,
        TintDto::Blue => Tint::Blue,
        TintDto::Purple => Tint::Purple,
        TintDto::Pink => Tint::Pink,
    }
}

fn path(clip: &Clip) -> Vec<(i64, i64)> {
    let steps = if clip.pace.ramp.is_some() {
        PATH_STEPS
    } else {
        1
    };
    (0..=steps)
        .filter_map(|step| {
            let at = clip.duration.ticks() / steps * step;
            Some((at, clip.source_at(time(at))?.ticks()))
        })
        .collect()
}

pub(crate) fn details(timeline: &Timeline, clip: &Clip) -> ClipDetailsDto {
    ClipDetailsDto {
        backward: clip.pace.direction == Direction::Backward,
        still: clip.pace.direction == Direction::Still,
        keep_pitch: clip.pace.keep_pitch,
        ramp: clip
            .rate_points()
            .into_iter()
            .map(|point| RatePointDto {
                at_ticks: point.at.ticks(),
                percent: point.rate * 100.0,
                curve: curve(point.easing),
            })
            .collect(),
        path: path(clip),
        group: clip.group.map(|group| *group.as_uuid()),
        name: clip.name.clone(),
        tint: clip.tint.map(tint_to),
        steady: steadying::seen(timeline, clip),
    }
}

pub(crate) fn commands(
    request: MontageDto,
    timeline: &Timeline,
    assets: &[Asset],
    transcripts: &Transcripts,
) -> Result<Vec<EditCommand>> {
    match request {
        MontageDto::PasteAttributes {
            content,
            clips,
            groups,
        } => paste_attributes(timeline, &content, &clips, &groups),
        MontageDto::ClearAttributes { clips, groups } => {
            clear_attributes(timeline, &clips, &groups)
        }
        MontageDto::Replace {
            clip,
            asset,
            source_start_ticks,
        } => {
            let asset = assets
                .iter()
                .find(|known| *known.id.as_uuid() == asset)
                .ok_or_else(|| invalid("unknown media"))?;
            let clip = find(timeline, clip)?.1;
            let from = time(source_start_ticks);
            replace(timeline, clip, (asset.id, asset.facts()), from, transcripts)
        }
        other => single(other, timeline).map(|command| vec![command]),
    }
}

fn single(request: MontageDto, timeline: &Timeline) -> Result<EditCommand> {
    Ok(match request {
        MontageDto::CloseGaps { track } => EditCommand::CloseGaps {
            track: track.map(TrackId::from_uuid),
        },
        MontageDto::ClearRange {
            start_ticks,
            end_ticks,
            close,
        } => EditCommand::ClearRange {
            start: time(start_ticks),
            end: time(end_ticks),
            ripple: close,
        },
        MontageDto::Freeze {
            clip,
            at_ticks,
            duration_ticks,
        } => EditCommand::Freeze {
            clip: ClipId::from_uuid(clip),
            at: timeline.canvas().frame_rate.frame_start(time(at_ticks)),
            duration: time(duration_ticks),
        },
        MontageDto::SetBackward { clip, backward } => {
            backward_command(find(timeline, clip)?.1, backward)?
        }
        MontageDto::SetRatePoint { clip, point } => {
            let clip = find(timeline, clip)?.1;
            let added = rate_point(point);
            let mut points = clip.rate_points();
            points.retain(|known| known.at != added.at);
            points.push(added);
            ramp(clip, &points)?
        }
        MontageDto::RemoveRatePoint { clip, at_ticks } => {
            let clip = find(timeline, clip)?.1;
            let mut points = clip.rate_points();
            points.retain(|known| known.at != time(at_ticks));
            ramp(clip, &points)?
        }
        MontageDto::SetRamp { clip, points } => {
            let points: Vec<_> = points.into_iter().map(rate_point).collect();
            ramp(find(timeline, clip)?.1, &points)?
        }
        MontageDto::FitDuration {
            clip,
            duration_ticks,
        } => fit(find(timeline, clip)?.1, time(duration_ticks))?,
        MontageDto::KeepPitch { clip, keep } => {
            let clip = find(timeline, clip)?.1;
            let pace = Pace {
                keep_pitch: keep,
                ..clip.pace.clone()
            };
            paced(clip, pace)?
        }
        MontageDto::Group { clips } => EditCommand::SetGroup {
            clips: ids(clips),
            group: Some(GroupId::generate()),
        },
        MontageDto::Ungroup { clips } => EditCommand::SetGroup {
            clips: ids(clips),
            group: None,
        },
        MontageDto::Rename { clip, name } => EditCommand::SetClipName {
            clip: ClipId::from_uuid(clip),
            name: Some(name.trim().to_owned()).filter(|name| !name.is_empty()),
        },
        MontageDto::Tint { clips, tint } => EditCommand::SetClipTint {
            clips: ids(clips),
            tint: tint.map(tint_from),
        },
        MontageDto::Mark {
            at_ticks,
            label,
            note,
            tint,
        } => EditCommand::AddMarker {
            marker: marker(MarkerId::generate(), at_ticks, &label, &note, tint),
        },
        MontageDto::SetMarker {
            marker,
            at_ticks,
            label,
            note,
            tint,
        } => EditCommand::SetMarker {
            marker: self::marker(MarkerId::from_uuid(marker), at_ticks, &label, &note, tint),
        },
        MontageDto::PasteAttributes { .. }
        | MontageDto::ClearAttributes { .. }
        | MontageDto::Replace { .. } => return Err(edit(&EditError::NotApplicable)),
    })
}

fn marker(id: MarkerId, at_ticks: i64, label: &str, note: &str, tint: Option<TintDto>) -> Marker {
    Marker {
        id,
        at: time(at_ticks),
        label: label.trim().to_owned(),
        note: note.trim().to_owned(),
        tint: tint.map(tint_from),
    }
}

fn rate_point(point: RatePointDto) -> RatePoint {
    RatePoint {
        at: time(point.at_ticks),
        rate: point.percent / 100.0,
        easing: easing(point.curve),
    }
}

fn paced(clip: &Clip, pace: Pace) -> Result<EditCommand> {
    let speed = clip.speed().filter(|_| pace.direction != Direction::Still);
    Ok(EditCommand::SetPace {
        clip: clip.id,
        speed: speed.ok_or_else(|| edit(&EditError::NotApplicable))?,
        pace,
        ripple: true,
    })
}

pub(crate) fn backward_command(clip: &Clip, backward: bool) -> Result<EditCommand> {
    if clip.pace.direction == Direction::Still {
        return Err(edit(&EditError::NotApplicable));
    }
    let direction = if backward {
        Direction::Backward
    } else {
        Direction::Forward
    };
    paced(clip, clip.paced(direction))
}

pub(crate) fn ramp(clip: &Clip, points: &[RatePoint]) -> Result<EditCommand> {
    if points.iter().any(|point| {
        !RATES.contains(&(point.rate * 100.0)) || point.at.is_negative() && points.len() == 1
    }) {
        return Err(invalid("the speed must be between 10 % and 1000 %"));
    }
    let ramp = if points.is_empty() {
        None
    } else {
        let ramp = clip.ramped(points);
        Some(ramp.ok_or_else(|| edit(&EditError::NotApplicable))?)
    };
    let pace = Pace {
        ramp,
        ..clip.pace.clone()
    };
    paced(clip, pace)
}

fn ratio(numerator: i64, denominator: i64) -> Option<Speed> {
    let largest = numerator.max(denominator);
    let mut shift = 0;
    while largest >> shift > i64::from(u32::MAX) {
        shift += 1;
    }
    let part = |ticks: i64| u32::try_from(ticks >> shift).ok();
    Speed::new(part(numerator)?, part(denominator)?).ok()
}

pub(crate) fn fit(clip: &Clip, duration: TimeCode) -> Result<EditCommand> {
    let wrong = || invalid("the speed must be between 10 % and 1000 %");
    let speed = clip
        .speed()
        .filter(|_| clip.pace.direction != Direction::Still)
        .ok_or_else(|| edit(&EditError::NotApplicable))?;
    if duration <= TimeCode::ZERO {
        return Err(wrong());
    }
    let played = speed.timeline_to_source(clip.duration);
    let speed = ratio(played.ticks(), duration.ticks()).ok_or_else(wrong)?;
    let percent = f64::from(speed.num()) * 100.0 / f64::from(speed.den());
    if !(10.0..=1000.0).contains(&percent) {
        return Err(wrong());
    }
    Ok(EditCommand::SetSpeed {
        clip: clip.id,
        speed,
        ripple: true,
    })
}

pub(crate) fn replace(
    timeline: &Timeline,
    clip: &Clip,
    (asset, facts): (AssetId, AssetFacts),
    source_start: TimeCode,
    transcripts: &Transcripts,
) -> Result<Vec<EditCommand>> {
    let set = |clip: ClipId| EditCommand::SetSource {
        clip,
        asset,
        source_start,
    };
    let mut parts: Vec<_> = timeline
        .clips()
        .filter(|(_, other)| other.id == clip.id || clip.link.is_some() && other.link == clip.link)
        .collect();
    parts.sort_by_key(|(_, other)| other.id != clip.id);
    let mut commands = Vec::new();
    for (track, part) in parts {
        let is_played = match track.kind {
            TrackKind::Video => facts.has_video,
            TrackKind::Audio => facts.has_audio,
            TrackKind::Caption => continue,
        };
        if is_played {
            commands.push(set(part.id));
        } else if part.id == clip.id {
            return Err(invalid("this media does not fit in the track of the clip"));
        } else {
            commands.push(EditCommand::SetLink {
                clips: vec![part.id],
                link: None,
            });
            commands.push(EditCommand::RemoveClips {
                clips: vec![part.id],
                ripple: false,
            });
        }
    }
    let speaks = main_track(timeline).is_some_and(|track| {
        track.clips.iter().any(|other| other.id == clip.id)
            && commands
                .iter()
                .any(|command| matches!(command, EditCommand::SetSource { .. }))
    });
    if speaks {
        let new = with_source(clip, asset, source_start);
        commands.extend(captions_under(timeline, &new, transcripts));
    }
    Ok(commands)
}

fn with_source(clip: &Clip, asset_id: AssetId, source_start: TimeCode) -> Clip {
    Clip {
        content: Content::Asset {
            asset_id,
            source_start,
            speed: clip.speed().unwrap_or(Speed::NORMAL),
        },
        ..clip.clone()
    }
}

fn targets<'a>(timeline: &'a Timeline, clips: &[Uuid]) -> Result<Vec<(TrackKind, &'a Clip)>> {
    let chosen = clips
        .iter()
        .map(|id| find(timeline, *id).map(|(_, clip)| (clip.id, clip.link)))
        .collect::<Result<Vec<_>>>()?;
    Ok(timeline
        .clips()
        .filter(|(_, clip)| {
            chosen
                .iter()
                .any(|(id, link)| *id == clip.id || link.is_some() && *link == clip.link)
        })
        .map(|(track, clip)| (track.kind, clip))
        .collect())
}

const fn applies(group: AttributeGroup, kind: TrackKind) -> bool {
    match group {
        AttributeGroup::Picture | AttributeGroup::Transition | AttributeGroup::Design => {
            matches!(kind, TrackKind::Video | TrackKind::Caption)
        }
        AttributeGroup::Color
        | AttributeGroup::Mask
        | AttributeGroup::Effects
        | AttributeGroup::Steady => {
            matches!(kind, TrackKind::Video)
        }
        AttributeGroup::Sound => matches!(kind, TrackKind::Audio),
        AttributeGroup::Speed => matches!(kind, TrackKind::Video | TrackKind::Audio),
    }
}

fn fresh_steps(clip: &Clip) -> Vec<ColorStep> {
    let steps = clip.color_steps.iter().cloned();
    let fresh = steps.map(|step| ColorStep {
        id: ColorStepId::generate(),
        ..step
    });
    fresh.collect()
}

const fn is_drawn(clip: &Clip) -> bool {
    matches!(
        clip.content,
        Content::Title { .. } | Content::Caption { .. } | Content::Shape { .. }
    )
}

fn designed(from: &Clip, to: &Clip) -> Vec<EditCommand> {
    if !is_drawn(to) || !is_drawn(from) && !from.graphic.is_plain() {
        return Vec::new();
    }
    vec![EditCommand::SetGraphic {
        clip: to.id,
        graphic: Graphic {
            design: from.graphic.design.clone(),
            entrance: from.graphic.entrance,
            exit: from.graphic.exit,
            ..to.graphic.clone()
        },
    }]
}

fn steadied(from: &Clip, to: &Clip) -> Vec<EditCommand> {
    let is_same = from.steady.map(|own| own.strength) == to.steady.map(|own| own.strength);
    if is_same || !matches!(to.content, Content::Asset { .. }) {
        return Vec::new();
    }
    vec![EditCommand::Stabilise {
        clip: to.id,
        strength: from.steady.map(|own| own.strength),
        path: None,
    }]
}

fn copied(from: &Clip, to: &Clip, group: AttributeGroup) -> Vec<EditCommand> {
    let clip = to.id;
    match group {
        AttributeGroup::Picture => vec![EditCommand::SetTransform {
            clip,
            transform: from.transform.clone(),
        }],
        AttributeGroup::Color => vec![
            EditCommand::SetColor {
                clip,
                color: from.color,
            },
            EditCommand::SetLut {
                clip,
                lut: from.lut.clone(),
            },
            EditCommand::SetColorSteps {
                clip,
                steps: fresh_steps(from),
            },
            EditCommand::SetCamera {
                clip,
                camera: from.camera,
            },
        ],
        AttributeGroup::Design => designed(from, to),
        AttributeGroup::Mask => vec![EditCommand::SetMask {
            clip,
            mask: from.mask.clone(),
        }],
        AttributeGroup::Sound => vec![EditCommand::SetSound {
            clip,
            sound: from.sound.clone(),
        }],
        AttributeGroup::Transition => vec![EditCommand::SetTransition {
            clip,
            transition: from.transition_in,
        }],
        AttributeGroup::Effects => {
            let mut commands = stacked(to, renewed(from.effects.clone()));
            commands.push(EditCommand::SetBlend {
                clip,
                blend: from.blend,
            });
            commands
        }
        AttributeGroup::Speed => Vec::new(),
        AttributeGroup::Steady => steadied(from, to),
    }
}

fn paste_attributes(
    timeline: &Timeline,
    content: &str,
    clips: &[Uuid],
    groups: &[AttributeGroup],
) -> Result<Vec<EditCommand>> {
    let copied: Vec<Copied> =
        serde_json::from_str(content).map_err(|_| invalid("the clipboard is not valid"))?;
    let from = |kind| {
        copied
            .iter()
            .find(|copied| copied.kind == kind)
            .map(|copied| &copied.clip)
    };
    apply_attributes(timeline, clips, groups, from)
}

fn clear_attributes(
    timeline: &Timeline,
    clips: &[Uuid],
    groups: &[AttributeGroup],
) -> Result<Vec<EditCommand>> {
    let content = Content::Asset {
        asset_id: AssetId::generate(),
        source_start: TimeCode::ZERO,
        speed: Speed::NORMAL,
    };
    let plain = Clip::new(
        ClipId::generate(),
        TimeCode::ZERO,
        TimeCode::from_millis(1000),
        content,
    );
    apply_attributes(timeline, clips, groups, |_| Some(&plain))
}

fn apply_attributes<'a>(
    timeline: &Timeline,
    clips: &[Uuid],
    groups: &[AttributeGroup],
    from: impl Fn(TrackKind) -> Option<&'a Clip>,
) -> Result<Vec<EditCommand>> {
    let targets = targets(timeline, clips)?;
    let mut commands = Vec::new();
    let mut paced = Vec::new();
    for (kind, to) in &targets {
        let Some(from) = from(*kind) else {
            continue;
        };
        let effects_first = [AttributeGroup::Effects]
            .iter()
            .chain(
                groups
                    .iter()
                    .filter(|group| **group != AttributeGroup::Effects),
            )
            .filter(|group| groups.contains(group) && applies(**group, *kind));
        for group in effects_first {
            commands.extend(copied(from, to, *group));
        }
    }
    if groups.contains(&AttributeGroup::Speed) {
        for (kind, to) in &targets {
            let is_done = to.link.is_some() && paced.contains(&to.link);
            let from = [*kind, TrackKind::Video, TrackKind::Audio]
                .into_iter()
                .find_map(&from);
            if let Some(from) = from.filter(|_| !is_done)
                && let Some((speed, pace)) = to.paced_like(from)
            {
                commands.push(EditCommand::SetPace {
                    clip: to.id,
                    speed,
                    pace,
                    ripple: true,
                });
                paced.push(to.link);
            }
        }
    }
    if commands.is_empty() {
        return Err(invalid("these clips cannot receive those settings"));
    }
    Ok(commands)
}

pub(crate) fn scene_cuts(clip: &Clip, cuts: &[TimeCode], frame: TimeCode) -> Vec<EditCommand> {
    let mut times: Vec<_> = clip
        .source_range()
        .into_iter()
        .flat_map(|range| cuts.iter().filter(move |cut| range.contains(**cut)))
        .filter_map(|cut| clip.elapsed_at(*cut))
        .filter(|at| *at >= frame && *at <= clip.duration - frame)
        .map(|at| clip.start + at)
        .collect();
    times.sort_unstable();
    times.dedup();
    times
        .into_iter()
        .rev()
        .map(|at| EditCommand::Split { clip: clip.id, at })
        .collect()
}
