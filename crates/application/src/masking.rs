use crate::manual::{find, updated, upright};
use crate::mapping::{edit, invalid, media};
use crate::tracking::{Area, Point, keyframes, runs};
use contracts::{LookProperty, MaskDto, MaskShapeDto, Result};
use domain::{
    Animated, Asset, CancelFlag, Clip, Content, Easing, EditCommand, EditError, Face, FaceFinder,
    Fit, Mask, MaskShape, MediaKind, TimeCode, Timeline, TrackKind, Transform,
};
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
    let current = clip.mask.as_ref();
    let kept = |property: fn(&Mask) -> &Animated, value| {
        current.map_or(Animated::Fixed(value), |mask| {
            updated(property(mask), value)
        })
    };
    EditCommand::SetMask {
        clip: clip.id,
        mask: mask.map(|mask| Mask {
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
        }),
    }
}

pub(crate) fn held(clip: &Clip, at: TimeCode) -> Result<EditCommand> {
    let mask = existing(clip)?;
    let still = |property: &Animated| Animated::Fixed(property.sample(at));
    let mask = Mask {
        x: still(&mask.x),
        y: still(&mask.y),
        width: still(&mask.width),
        height: still(&mask.height),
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

pub(crate) fn placed(clip: &Clip, [x, y, width, height]: [Animated; 4]) -> EditCommand {
    let (shape, feather, inverted) = clip
        .mask
        .as_ref()
        .map_or((MaskShape::Ellipse, FEATHER, false), |mask| {
            (mask.shape, mask.feather, mask.inverted)
        });
    command(
        clip,
        Mask {
            shape,
            x,
            y,
            width,
            height,
            feather,
            inverted,
        },
    )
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

fn on_canvas(
    area: Area,
    picture: (u32, u32),
    canvas: (u32, u32),
    transform: &Transform,
    at: TimeCode,
) -> Area {
    let (picture, canvas) = (sides(picture), sides(canvas));
    let ratios = [canvas[0] / picture[0], canvas[1] / picture[1]];
    let factor = match transform.fit {
        Fit::Cover => ratios[0].max(ratios[1]),
        Fit::Contain => ratios[0].min(ratios[1]),
    };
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
    let within = |value: f32, range: &std::ops::RangeInclusive<f32>| {
        value.clamp(*range.start(), *range.end())
    };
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

struct Search<'a> {
    timeline: &'a Timeline,
    target: &'a Clip,
    assets: &'a [Asset],
    finder: &'a dyn FaceFinder,
}

impl Search<'_> {
    fn points(&self, clip: &Clip) -> Result<Vec<Point>> {
        let Content::Asset {
            asset_id,
            source_start,
            speed,
        } = &clip.content
        else {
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
            .map(|at| *source_start + speed.timeline_to_source(*at))
            .collect();
        let mut faces = self
            .finder
            .faces(asset, &sources, &CancelFlag::default())
            .map_err(media)?;
        if let [only] = &faces[..] {
            faces = vec![only.clone(); times.len()];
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
