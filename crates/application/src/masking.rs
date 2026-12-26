use crate::framing;
use crate::manual::{find, updated, upright};
use crate::mapping::{edit, invalid, media};
use crate::steadying;
use crate::tracking::{Area, Point, keyframes, runs};
use contracts::{LookProperty, MaskDto, MaskShapeDto, Result};
use domain::{
    Animated, Asset, CancelFlag, Clip, Content, Easing, EditCommand, EditError, Face, FaceFinder,
    Fit, Keyframe, Mask, MaskShape, MediaKind, TimeCode, Timeline, Track, TrackKind, Transform,
};
use std::ops::RangeInclusive;
use uuid::Uuid;

const STEP: TimeCode = TimeCode::from_millis(66);
const LIMIT: i64 = 1200;
const WIDTH: f32 = 1.6;
const HEIGHT: f32 = 2.1;
const FEATHER: f32 = 0.2;

fn command(clip: &Clip, mask: Mask) -> EditCommand {
    EditCommand::SetMask {
        clip: clip.id,
        mask: Some(mask),
    }
}

fn existing(clip: &Clip) -> Result<Mask> {
    clip.mask
        .clone()
        .ok_or_else(|| edit(&EditError::NotApplicable))
}

pub(crate) fn changed(clip: &Clip, mask: Option<MaskDto>) -> EditCommand {
    EditCommand::SetMask {
        clip: clip.id,
        mask: mask.map(|mask| masked(clip.mask.as_ref(), mask)),
    }
}

pub(crate) fn moves(mask: &Mask) -> bool {
    [&mask.x, &mask.y, &mask.width, &mask.height]
        .iter()
        .any(|part| matches!(part, Animated::Keyframes(_)))
}

pub(crate) fn masked(current: Option<&Mask>, mask: MaskDto) -> Mask {
    let kept = |property: fn(&Mask) -> &Animated, value| {
        current.map_or(Animated::Fixed(value), |mask| {
            updated(property(mask), value)
        })
    };
    Mask {
        shape: match mask.shape {
            MaskShapeDto::Rectangle => MaskShape::Rectangle,
            MaskShapeDto::Ellipse => MaskShape::Ellipse,
        },
        x: kept(|mask| &mask.x, mask.x),
        y: kept(|mask| &mask.y, mask.y),
        width: kept(|mask| &mask.width, mask.width),
        height: kept(|mask| &mask.height, mask.height),
        feather: mask.feather,
        inverted: mask.inverted,
        follows: current.is_some_and(|own| own.follows && moves(own)),
    }
}

pub(crate) fn held(timeline: &Timeline, clip: Uuid, at: TimeCode) -> Result<EditCommand> {
    let (_, clip) = find(timeline, clip)?;
    let mask = existing(clip)?;
    let steadied = clip
        .source_at(at)
        .filter(|_| mask.follows)
        .and_then(|source| timeline.steadied(clip, source));
    let place = [mask.x.sample(at), mask.y.sample(at)];
    let [x, y] = steadied.map_or(place, |own| own.view.shown_at(place, own.tallness));
    let zoom = steadied.map_or(1.0, |own| own.view.zoom);
    let still = |size: &Animated| {
        let shown = size.sample(at) * zoom;
        Animated::Fixed(shown.clamp(*Mask::SIZES.start(), *Mask::SIZES.end()))
    };
    let mask = Mask {
        x: Animated::Fixed(x),
        y: Animated::Fixed(y),
        width: still(&mask.width),
        height: still(&mask.height),
        follows: false,
        ..mask
    };
    Ok(command(clip, mask))
}

pub(crate) fn animated(
    clip: &Clip,
    property: LookProperty,
    change: impl FnOnce(&Animated) -> Animated,
) -> Result<EditCommand> {
    let mut mask = existing(clip)?;
    let animated = match property {
        LookProperty::MaskX => &mut mask.x,
        LookProperty::MaskY => &mut mask.y,
        LookProperty::MaskWidth => &mut mask.width,
        LookProperty::MaskHeight => &mut mask.height,
        _ => return Err(edit(&EditError::NotApplicable)),
    };
    *animated = change(animated);
    Ok(command(clip, mask))
}

pub(crate) fn placed(clip: &Clip, area: [Animated; 4]) -> EditCommand {
    command(clip, around_face(clip, clip.mask.as_ref(), area))
}

pub(crate) fn around_face(
    clip: &Clip,
    current: Option<&Mask>,
    [x, y, width, height]: [Animated; 4],
) -> Mask {
    let (shape, feather, inverted) = current.map_or((MaskShape::Ellipse, FEATHER, false), |mask| {
        (mask.shape, mask.feather, mask.inverted)
    });
    Mask {
        shape,
        x,
        y,
        width,
        height,
        feather,
        inverted,
        follows: matches!(clip.content, Content::Asset { .. }),
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay below the f32 integer limit"
)]
fn sides((width, height): (u32, u32)) -> [f32; 2] {
    [width.max(1) as f32, height.max(1) as f32]
}

fn around(face: &Face, picture: (u32, u32)) -> Area {
    let [width, height] = sides(picture);
    Area {
        x: face.x,
        y: face.y,
        width: face.width * WIDTH,
        height: face.width * HEIGHT * width / height,
    }
}

fn fitted(picture: (u32, u32), canvas: (u32, u32), fit: Fit) -> f32 {
    let (picture, canvas) = (sides(picture), sides(canvas));
    let ratios = [canvas[0] / picture[0], canvas[1] / picture[1]];
    match fit {
        Fit::Cover => ratios[0].max(ratios[1]),
        Fit::Contain => ratios[0].min(ratios[1]),
    }
}

fn on_canvas(
    area: Area,
    picture: (u32, u32),
    canvas: (u32, u32),
    transform: &Transform,
    at: TimeCode,
) -> Area {
    let factor = fitted(picture, canvas, transform.fit);
    let (picture, canvas) = (sides(picture), sides(canvas));
    let shown = picture.map(|side| side * factor * transform.scale.sample(at));
    let (sin, cos) = transform.rotation.sample(at).to_radians().sin_cos();
    let across = (area.x - 0.5) * shown[0];
    let down = (area.y - 0.5) * shown[1];
    let radii = [area.width * shown[0], area.height * shown[1]];
    Area {
        x: 0.5 + transform.x.sample(at) + (across * cos - down * sin) / canvas[0],
        y: 0.5 + transform.y.sample(at) + (across * sin + down * cos) / canvas[1],
        width: (radii[0] * cos).hypot(radii[1] * sin) / canvas[0],
        height: (radii[0] * sin).hypot(radii[1] * cos) / canvas[1],
    }
}

fn allowed(area: Area) -> Area {
    let within =
        |value: f32, range: &RangeInclusive<f32>| value.clamp(*range.start(), *range.end());
    Area {
        x: within(area.x, &Mask::PLACES),
        y: within(area.y, &Mask::PLACES),
        width: within(area.width, &Mask::SIZES),
        height: within(area.height, &Mask::SIZES),
    }
}

fn jumps(transform: &Transform) -> Vec<TimeCode> {
    [
        &transform.x,
        &transform.y,
        &transform.scale,
        &transform.rotation,
    ]
    .into_iter()
    .filter_map(|property| match property {
        Animated::Fixed(_) => None,
        Animated::Keyframes(frames) => Some(frames),
    })
    .flat_map(|frames| frames.windows(2))
    .filter(|pair| pair[0].easing == Easing::Hold)
    .map(|pair| pair[1].at)
    .collect()
}

struct Below<'a> {
    clip: &'a Clip,
    growth: [f32; 2],
    transform: Transform,
}

struct Reframing<'a> {
    timeline: &'a Timeline,
    assets: &'a [Asset],
    layer: &'a Clip,
    tracks: &'a [Track],
    to: (u32, u32),
}

impl Reframing<'_> {
    fn below(&self, at: TimeCode) -> Option<Below<'_>> {
        let last = self.layer.duration - TimeCode::from_ticks(1);
        let time = self.layer.start + at.clamp(TimeCode::ZERO, last);
        let shown = |track: &&Track| track.kind == TrackKind::Video && !track.state.hidden;
        let mut tracks = self.tracks.iter().rev().filter(shown);
        let (clip, asset) = tracks.find_map(|track| {
            let clip = track.clip_at(time).filter(|clip| !clip.disabled)?;
            let Content::Asset { asset_id, .. } = &clip.content else {
                return None;
            };
            let asset = self.assets.iter().find(|asset| asset.id == *asset_id)?;
            Some((clip, asset))
        })?;
        let canvas = self.timeline.canvas();
        let (from, picture) = ((canvas.width, canvas.height), upright(asset));
        let fit = clip.transform.fit;
        let growth = fitted(picture, self.to, fit) / fitted(picture, from, fit);
        let (old, new) = (sides(from), sides(self.to));
        Some(Below {
            clip,
            growth: [growth * old[0] / new[0], growth * old[1] / new[1]],
            transform: framing::reframed(&clip.transform, picture, from, self.to)
                .unwrap_or_else(|| clip.transform.clone()),
        })
    }

    fn property(
        &self,
        property: &Animated,
        range: &RangeInclusive<f32>,
        change: fn(&Below<'_>, TimeCode, f32) -> f32,
    ) -> Animated {
        let changed = |at: TimeCode, value: f32| {
            let moved = |below: Below<'_>| {
                let elapsed = self.layer.start + at - below.clip.start;
                change(&below, elapsed, value)
            };
            let value = self.below(at).map_or(value, moved);
            value.clamp(*range.start(), *range.end())
        };
        let Animated::Keyframes(frames) = property else {
            return Animated::Fixed(changed(TimeCode::ZERO, property.sample(TimeCode::ZERO)));
        };
        let mut frames = frames.clone();
        for at in self.moves() {
            let next = frames.partition_point(|frame| frame.at < at);
            let is_new = frames.get(next).is_none_or(|frame| frame.at != at);
            if let Some(before) = next.checked_sub(1).filter(|_| is_new) {
                let (value, easing) = (property.sample(at), frames[before].easing);
                frames.insert(next, Keyframe { at, value, easing });
            }
        }
        for frame in &mut frames {
            frame.value = changed(frame.at, frame.value);
        }
        Animated::Keyframes(frames)
    }

    fn moves(&self) -> Vec<TimeCode> {
        let clips = self.tracks.iter().flat_map(|track| &track.clips);
        clips
            .flat_map(|clip| {
                [&clip.transform.x, &clip.transform.y]
                    .into_iter()
                    .filter_map(|property| match property {
                        Animated::Fixed(_) => None,
                        Animated::Keyframes(frames) => Some(frames),
                    })
                    .flatten()
                    .map(|frame| clip.start + frame.at)
                    .filter(|at| (clip.start..clip.end()).contains(at))
            })
            .filter(|at| (self.layer.start..self.layer.end()).contains(at))
            .map(|at| at - self.layer.start)
            .collect()
    }
}

pub(crate) fn reframed(timeline: &Timeline, assets: &[Asset], to: (u32, u32)) -> Vec<EditCommand> {
    if (timeline.canvas().width, timeline.canvas().height) == to {
        return Vec::new();
    }
    let tracks = timeline.tracks();
    let layers = tracks
        .iter()
        .enumerate()
        .flat_map(|(index, track)| track.clips.iter().map(move |clip| (index, clip)));
    layers
        .filter(|(_, clip)| clip.content == Content::Adjustment)
        .filter_map(|(index, layer)| {
            let mask = layer.mask.clone()?;
            let reframing = Reframing {
                timeline,
                assets,
                layer,
                tracks: &tracks[..index],
                to,
            };
            let changed = Mask {
                x: reframing.property(&mask.x, &Mask::PLACES, |below, at, value| {
                    let away = value - 0.5 - below.clip.transform.x.sample(at);
                    0.5 + below.transform.x.sample(at) + away * below.growth[0]
                }),
                y: reframing.property(&mask.y, &Mask::PLACES, |below, at, value| {
                    let away = value - 0.5 - below.clip.transform.y.sample(at);
                    0.5 + below.transform.y.sample(at) + away * below.growth[1]
                }),
                width: reframing.property(&mask.width, &Mask::SIZES, |below, _, value| {
                    value * below.growth[0]
                }),
                height: reframing.property(&mask.height, &Mask::SIZES, |below, _, value| {
                    value * below.growth[1]
                }),
                ..mask
            };
            Some(command(layer, changed))
        })
        .collect()
}

struct Search<'a> {
    timeline: &'a Timeline,
    target: &'a Clip,
    assets: &'a [Asset],
    finder: &'a dyn FaceFinder,
}

impl Search<'_> {
    fn points(&self, clip: &Clip) -> Result<Vec<Point>> {
        let Content::Asset { asset_id, .. } = &clip.content else {
            return Ok(Vec::new());
        };
        let known = |asset: &&Asset| asset.id == *asset_id && asset.facts().has_video;
        let Some(asset) = self.assets.iter().find(known) else {
            return Ok(Vec::new());
        };
        let is_other = clip.id != self.target.id;
        let start = self.target.start.max(clip.start) - clip.start;
        let end = self.target.end().min(clip.end()) - clip.start;
        let cuts = if is_other {
            jumps(&clip.transform)
        } else {
            Vec::new()
        };
        let step = TimeCode::from_ticks(self.target.duration.ticks() / LIMIT).max(STEP);
        let mut times: Vec<_> = (0..=LIMIT)
            .map(|index| start + TimeCode::from_ticks(step.ticks() * index))
            .chain(cuts.iter().copied())
            .filter(|at| (start..end).contains(at))
            .collect();
        times.sort_unstable();
        times.dedup();
        let is_still = asset.info.kind == MediaKind::Image;
        let sources: Vec<_> = times
            .iter()
            .take(if is_still { 1 } else { times.len() })
            .filter_map(|at| clip.source_at(*at))
            .collect();
        let mut faces = self
            .finder
            .faces(asset, &sources, &CancelFlag::default())
            .map_err(media)?;
        if let [only] = &faces[..] {
            faces = vec![only.clone(); times.len()];
        }
        if is_other {
            faces = steadying::faces_shown(self.timeline, clip, &sources, faces);
        }
        let picture = upright(asset);
        let canvas = self.timeline.canvas();
        let area = |face: &Face, at| {
            let area = around(face, picture);
            allowed(if is_other {
                let canvas = (canvas.width, canvas.height);
                on_canvas(area, picture, canvas, &clip.transform, at)
            } else {
                area
            })
        };
        Ok(runs(&times, &faces)
            .iter()
            .flat_map(|run| {
                run.iter().enumerate().map(|(index, (at, face))| Point {
                    at: clip.start + *at - self.target.start,
                    area: area(face, *at),
                    is_cut: index == 0 || cuts.contains(at),
                })
            })
            .collect())
    }

    fn below(&self) -> Result<Vec<Point>> {
        let tracks = self.timeline.tracks();
        let above = tracks
            .iter()
            .position(|track| track.clips.iter().any(|clip| clip.id == self.target.id))
            .unwrap_or(0);
        let shown = tracks[..above]
            .iter()
            .rev()
            .filter(|track| track.kind == TrackKind::Video && !track.state.hidden);
        for track in shown {
            let mut points = Vec::new();
            for clip in &track.clips {
                let is_under = clip.start < self.target.end() && self.target.start < clip.end();
                if is_under && !clip.disabled {
                    points.extend(self.points(clip)?);
                }
            }
            if !points.is_empty() {
                return Ok(points);
            }
        }
        Ok(Vec::new())
    }
}

pub(crate) fn on_face(
    timeline: &Timeline,
    clip: Uuid,
    assets: &[Asset],
    finder: &dyn FaceFinder,
) -> Result<[Animated; 4]> {
    let (track, target) = find(timeline, clip)?;
    let search = Search {
        timeline,
        target,
        assets,
        finder,
    };
    let points = match &target.content {
        Content::Asset { .. } if track.kind == TrackKind::Video => search.points(target)?,
        Content::Adjustment => search.below()?,
        _ => {
            return Err(invalid(
                "only video clips and adjustment layers can follow a face",
            ));
        }
    };
    if points.is_empty() {
        return Err(invalid("no face was found"));
    }
    Ok(keyframes(&points))
}
