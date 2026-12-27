use crate::manual::find;
use crate::mapping::{invalid, media_of};
use contracts::{Result, SteadyDto};
use domain::{
    Asset, CameraMeter, CameraPath, CancelFlag, Clip, ClipId, Content, EditCommand, Face,
    MAX_CAMERA_STEPS, MediaKind, SequenceId, Steadied, TimeCode, TimeRange, Timeline, TrackKind,
};
use std::ops::RangeInclusive;
use std::sync::Arc;
use uuid::Uuid;

const MARGIN: TimeCode = TimeCode::from_millis(1000);
const STRENGTHS: RangeInclusive<f32> = 1.0..=100.0;

pub(crate) fn seen(timeline: &Timeline, clip: &Clip) -> Option<SteadyDto> {
    clip.steady.map(|steady| SteadyDto {
        strength_percent: steady.strength * 100.0,
        zoom_percent: steady.zoom * 100.0,
        is_measured: timeline.is_camera_known(clip),
        is_too_shaky: steady.is_at_the_limit(),
    })
}

pub(crate) fn strength(percent: f32) -> Result<f32> {
    if STRENGTHS.contains(&percent) {
        Ok(percent / 100.0)
    } else {
        Err(invalid("the strength must be between 1 and 100"))
    }
}

pub(crate) fn changed(
    timeline: &Timeline,
    clip: Uuid,
    percent: Option<f32>,
) -> Result<EditCommand> {
    let (_, clip) = find(timeline, clip)?;
    Ok(EditCommand::Stabilise {
        clip: clip.id,
        strength: percent.map(strength).transpose()?,
        path: None,
    })
}

pub(crate) fn filmed<'a>(
    timeline: &'a Timeline,
    clip: ClipId,
    assets: &'a [Asset],
) -> Result<(&'a Clip, &'a Asset)> {
    let (track, clip) = find(timeline, *clip.as_uuid())?;
    let asset = match &clip.content {
        Content::Asset { asset_id, .. } if track.kind == TrackKind::Video => {
            assets.iter().find(|asset| asset.id == *asset_id)
        }
        _ => None,
    };
    asset
        .filter(|asset| asset.info.kind == MediaKind::Video)
        .map(|asset| (clip, asset))
        .ok_or_else(|| invalid("only video clips can be stabilised"))
}

fn measured_range(clip: &Clip, asset: &Asset) -> Option<TimeRange> {
    let used = clip.source_range()?;
    let end = used.end() + MARGIN;
    let end = asset
        .info
        .duration
        .map_or(end, |last| end.min(last.max(used.end())));
    TimeRange::new((used.start() - MARGIN).max(TimeCode::ZERO), end).ok()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the limit of frames is far below the f64 integer limit"
)]
fn has_too_many_frames(range: TimeRange, asset: &Asset) -> bool {
    asset.info.frame_rate.is_some_and(|rate| {
        range.duration().as_seconds() / rate.frame_duration().as_seconds() > MAX_CAMERA_STEPS as f64
    })
}

pub(crate) fn measured(
    (clip, asset): (&Clip, &Asset),
    meter: &dyn CameraMeter,
    cancel: &CancelFlag,
    progress: &dyn Fn(f32),
) -> Result<Arc<CameraPath>> {
    let range = measured_range(clip, asset)
        .filter(|range| !has_too_many_frames(*range, asset))
        .ok_or_else(|| invalid("the clip is too long to be stabilised"))?;
    meter
        .camera_path(asset, range, cancel, progress)
        .map(Arc::new)
        .map_err(|error| media_of(error, [asset]))
}

pub(crate) struct Unmeasured {
    pub(crate) scope: Option<SequenceId>,
    pub(crate) clip: ClipId,
    pub(crate) strength: f32,
}

pub(crate) fn unmeasured(before: &Timeline, after: &Timeline) -> Vec<Unmeasured> {
    let is_old = |clip: &Clip| {
        let nested = before.sequences().iter().map(domain::Sequence::tracks);
        nested
            .chain([before.tracks()])
            .flatten()
            .flat_map(|track| &track.clips)
            .find(|own| own.id == clip.id)
            .is_some_and(|own| own.steady == clip.steady && !before.is_camera_known(own))
    };
    let nested = after
        .sequences()
        .iter()
        .map(|sequence| (Some(sequence.id()), sequence.tracks()));
    std::iter::once((None, after.tracks()))
        .chain(nested)
        .flat_map(|(scope, tracks)| {
            let clips = tracks.iter().flat_map(|track| &track.clips);
            clips.map(move |clip| (scope, clip))
        })
        .filter(|(_, clip)| !after.is_camera_known(clip) && !is_old(clip))
        .filter_map(|(scope, clip)| {
            Some(Unmeasured {
                scope,
                clip: clip.id,
                strength: clip.steady?.strength,
            })
        })
        .collect()
}

pub(crate) fn face_shown(steadied: Option<Steadied>, face: Face) -> Face {
    let Some(Steadied { view, tallness }) = steadied else {
        return face;
    };
    let [x, y] = view.shown_at([face.x, face.y], tallness);
    Face {
        x,
        y,
        width: face.width * view.zoom,
    }
}

pub(crate) fn faces_shown(
    timeline: &Timeline,
    clip: &Clip,
    sources: &[TimeCode],
    faces: Vec<Vec<Face>>,
) -> Vec<Vec<Face>> {
    if clip.steady.is_none() {
        return faces;
    }
    sources
        .iter()
        .zip(faces)
        .map(|(source, found)| {
            let steadied = timeline.steadied(clip, *source);
            let shown = found.into_iter().map(|face| face_shown(steadied, face));
            shown.collect()
        })
        .collect()
}
