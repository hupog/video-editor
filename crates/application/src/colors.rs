use crate::manual::find;
use crate::mapping::{self, edit, internal, invalid, media};
use crate::masking;
use contracts::{CameraLogDto, ColorChangeDto, ColorLookDto, ColorStepDto, Result, ToneDto};
use domain::{
    Asset, AssetId, CameraLog, Clip, ClipId, ColorLook, ColorMeasure, ColorStep, ColorStepId,
    EditCommand, EditError, MAX_COLOR_STEPS, MediaPreview, TimeCode, Timeline, Tone, TrackKind,
    hue_saturation_light, ready_looks,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;

const CAMERAS: [(CameraLog, CameraLogDto); 5] = [
    (CameraLog::None, CameraLogDto::None),
    (CameraLog::SLog3, CameraLogDto::SLog3),
    (CameraLog::CLog3, CameraLogDto::CLog3),
    (CameraLog::VLog, CameraLogDto::VLog),
    (CameraLog::DLog, CameraLogDto::DLog),
];
const MOMENTS: [i64; 3] = [1, 2, 3];

pub(crate) type Assets = HashMap<AssetId, Asset>;

pub(crate) fn camera(log: CameraLog) -> CameraLogDto {
    let mut known = CAMERAS.iter();
    known
        .find(|(own, _)| *own == log)
        .map_or(CameraLogDto::None, |(_, shown)| *shown)
}

fn camera_from(log: CameraLogDto) -> CameraLog {
    let mut known = CAMERAS.iter();
    known
        .find(|(_, shown)| *shown == log)
        .map_or(CameraLog::None, |(own, _)| *own)
}

fn translated<T: DeserializeOwned>(
    value: impl Serialize,
    left_out: &[&str],
) -> serde_json::Result<T> {
    let mut value = serde_json::to_value(value)?;
    if let Value::Object(fields) = &mut value {
        fields.retain(|name, _| !left_out.contains(&name.as_str()));
    }
    serde_json::from_value(value)
}

pub(crate) fn steps(clip: &Clip) -> Vec<ColorStepDto> {
    let shown = |step: &ColorStep| {
        let plain: ColorStepDto = translated(step, &["mask"])?;
        Ok(ColorStepDto {
            mask: step.mask.as_ref().map(mapping::mask),
            follows: step.mask.as_ref().is_some_and(masking::moves),
            ..plain
        })
    };
    let steps = clip.color_steps.iter();
    steps
        .filter_map(|step| {
            shown(step)
                .inspect_err(|error: &serde_json::Error| {
                    tracing::error!(%error, "a color step could not be shown");
                })
                .ok()
        })
        .collect()
}

fn step_from(step: ColorStepDto, current: &[ColorStep]) -> Result<ColorStep> {
    let mask = step.mask;
    let mut step: ColorStep = translated(step, &["mask", "follows"])
        .map_err(|_| invalid("the color step is not valid"))?;
    let before = current.iter().find(|own| own.id == step.id);
    let before = before.and_then(|own| own.mask.as_ref());
    step.mask = mask.map(|mask| masking::masked(before, mask));
    Ok(step)
}

pub(crate) fn placed(clip: &Clip, steps: Vec<ColorStep>) -> Result<EditCommand> {
    if steps.len() > MAX_COLOR_STEPS {
        return Err(invalid("a clip takes up to 8 color steps"));
    }
    Ok(EditCommand::SetColorSteps {
        clip: clip.id,
        steps,
    })
}

pub(crate) fn dressed(clip: &Clip, look: &ColorLook, strength: f32) -> Result<Vec<EditCommand>> {
    let (base, steps) = look.on(clip, strength.clamp(0.0, 1.0));
    let id = clip.id;
    let mut commands = vec![placed(clip, steps)?];
    commands.extend((base.color != clip.color).then_some(EditCommand::SetColor {
        clip: id,
        color: base.color,
    }));
    commands.extend((base.lut != clip.lut).then_some(EditCommand::SetLut {
        clip: id,
        lut: base.lut,
    }));
    Ok(commands)
}

pub(crate) fn pictured(timeline: &Timeline, id: Uuid) -> Result<&Clip> {
    let (track, clip) = find(timeline, id)?;
    if track.kind == TrackKind::Video {
        Ok(clip)
    } else {
        Err(edit(&EditError::NotApplicable))
    }
}

pub(crate) fn changed(
    timeline: &Timeline,
    clips: &[Uuid],
    change: &ColorChangeDto,
) -> Result<Vec<EditCommand>> {
    let mut commands = Vec::new();
    for id in clips {
        let clip = pictured(timeline, *id)?;
        match change {
            ColorChangeDto::Steps { steps } => {
                let steps = steps.iter().cloned();
                let steps = steps.map(|step| step_from(step, &clip.color_steps));
                commands.push(placed(clip, steps.collect::<Result<_>>()?)?);
            }
            ColorChangeDto::UseLook { content, strength } => {
                let look: ColorLook = serde_json::from_str(content)
                    .map_err(|_| invalid("the saved color look is not valid"))?;
                commands.extend(dressed(clip, &look, *strength)?);
            }
            ColorChangeDto::SetCamera { camera } => commands.push(EditCommand::SetCamera {
                clip: clip.id,
                camera: camera_from(*camera),
            }),
        }
    }
    Ok(commands)
}

pub(crate) fn looks(saved: &[ColorLook]) -> Result<Vec<ColorLookDto>> {
    let ready = ready_looks().into_iter();
    let ready = ready.map(|(english, look)| (Some(english), look));
    let own = saved.iter().cloned().map(|look| (None, look));
    ready
        .chain(own)
        .map(|(english, look)| {
            Ok(ColorLookDto {
                content: serde_json::to_string(&look).map_err(|error| internal(&error))?,
                name: look.name,
                english,
            })
        })
        .collect()
}

pub(crate) fn named_look(saved: &[ColorLook], name: &str) -> Option<ColorLook> {
    let wanted = name.trim().to_lowercase();
    let is_wanted = |known: &str| known.to_lowercase() == wanted;
    let own = saved.iter().find(|look| is_wanted(&look.name)).cloned();
    own.or_else(|| {
        let mut ready = ready_looks().into_iter();
        let found = ready.find(|(english, look)| is_wanted(english) || is_wanted(&look.name));
        found.map(|(_, look)| look)
    })
}

fn moments(clip: &Clip) -> impl Iterator<Item = TimeCode> {
    let (start, quarter) = (clip.start, clip.duration.ticks() / 4);
    MOMENTS
        .into_iter()
        .map(move |part| start + TimeCode::from_ticks(quarter * part))
}

fn measured(
    preview: &dyn MediaPreview,
    (timeline, assets): (&Timeline, &Assets),
    times: impl Iterator<Item = TimeCode>,
) -> Result<ColorMeasure> {
    let rate = timeline.canvas().frame_rate;
    let pictures = times.map(|at| preview.frame(timeline, assets, rate.snap(at)));
    let pictures: Vec<_> = pictures
        .collect::<std::result::Result<_, _>>()
        .map_err(media)?;
    Ok(ColorMeasure::of(&pictures))
}

pub(crate) fn seen_color(
    preview: &dyn MediaPreview,
    timeline: &Timeline,
    assets: &Assets,
    clip: Uuid,
) -> Result<ColorMeasure> {
    let clip = pictured(timeline, clip)?;
    let seen = timeline.measured(clip.id, |_| true);
    measured(preview, (&seen, assets), moments(clip))
}

pub(crate) fn still_color(
    preview: &dyn MediaPreview,
    still: &domain::Still,
    assets: &Assets,
) -> Result<ColorMeasure> {
    let at = std::iter::once(still.at);
    measured(preview, (&still.timeline, assets), at)
}

pub(crate) fn balanced(
    preview: &dyn MediaPreview,
    timeline: &Timeline,
    assets: &Assets,
    clip: Uuid,
    at: Option<TimeCode>,
) -> Result<EditCommand> {
    let clip = pictured(timeline, clip)?;
    let seen = timeline.measured(clip.id, |_| false);
    let inside = at.filter(|at| clip.start <= *at && *at < clip.end());
    let measure = match inside {
        Some(at) => measured(preview, (&seen, assets), std::iter::once(at))?,
        None => measured(preview, (&seen, assets), moments(clip))?,
    };
    let others = clip.color_steps.iter();
    let others = others
        .filter(|step| step.name != ColorStep::BALANCE)
        .cloned();
    let steps = std::iter::once(measure.balanced()).chain(others);
    placed(clip, steps.collect())
}

pub(crate) fn matched(
    preview: &dyn MediaPreview,
    timeline: &Timeline,
    assets: &Assets,
    clip: Uuid,
    goal: &ColorMeasure,
) -> Result<EditCommand> {
    let clip = pictured(timeline, clip)?;
    let is_other = |step: &ColorStep| step.name != ColorStep::MATCH;
    let seen = timeline.measured(clip.id, is_other);
    let own = measured(preview, (&seen, assets), moments(clip))?;
    let others = clip.color_steps.iter().filter(|step| is_other(step));
    let steps = others.cloned().chain([own.matching(goal)]);
    placed(clip, steps.collect())
}

pub(crate) fn tone_at(
    preview: &dyn MediaPreview,
    timeline: &Timeline,
    assets: &Assets,
    (clip, step): (Uuid, Uuid),
    (at, place): (TimeCode, [f32; 2]),
) -> Result<ToneDto> {
    let clip = pictured(timeline, clip)?;
    let seen = timeline.before_step(clip.id, ColorStepId::from_uuid(step));
    let at = timeline.canvas().frame_rate.snap(at);
    let picture = preview.frame(&seen, assets, at).map_err(media)?;
    let color = ColorMeasure::color_at(&picture, place);
    let tone = Tone::around(hue_saturation_light(color));
    translated(tone, &[]).map_err(|error| internal(&error))
}

pub(crate) fn followed(
    clip: &Clip,
    step: ColorStepId,
    area: [domain::Animated; 4],
) -> Result<EditCommand> {
    let mut steps = clip.color_steps.clone();
    let found = steps.iter_mut().find(|own| own.id == step);
    let found = found.ok_or_else(|| invalid("the clip does not have this color step"))?;
    found.mask = Some(masking::around_face(clip, found.mask.as_ref(), area));
    placed(clip, steps)
}

pub(crate) fn clip_id(clip: Uuid) -> ClipId {
    ClipId::from_uuid(clip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{ColorLineDto, MaskDto, MaskShapeDto};
    use domain::{ColorCurves, Content};

    fn clip() -> Clip {
        let length = TimeCode::from_millis(1000);
        Clip::new(
            ClipId::generate(),
            TimeCode::ZERO,
            length,
            Content::Adjustment,
        )
    }

    fn full() -> ColorStep {
        let mut step = ColorStep::named("Piel");
        step.exposure = 0.3;
        step.shadow_tint = [0.1, 0.0, -0.1];
        step.tone = Some(Tone::SKIN);
        step.curves.hue_light = vec![[0.2, -0.5], [0.7, 0.25]];
        let mask = MaskDto::new(MaskShapeDto::Ellipse);
        step.mask = Some(masking::masked(None, mask));
        step
    }

    #[test]
    fn a_step_goes_to_the_screen_and_comes_back_the_same() {
        let mut clip = clip();
        clip.color_steps = vec![full()];
        let shown = steps(&clip);
        assert_eq!(shown[0].tone, Some(ToneDto::SKIN));
        assert!(!shown[0].follows && shown[0].mask.is_some());
        let back = step_from(shown[0].clone(), &clip.color_steps).unwrap();
        assert_eq!(back, clip.color_steps[0]);
        let plain = ColorStepDto::default();
        let id = plain.id;
        let expected = ColorStep {
            id: ColorStepId::from_uuid(id),
            ..ColorStep::default()
        };
        assert_eq!(step_from(plain, &[]).unwrap(), expected);
        let sky: Tone = translated(ToneDto::SKY, &[]).unwrap();
        assert_eq!(sky, Tone::SKY);
        for log in CameraLogDto::ALL {
            assert_eq!(camera(camera_from(log)), log);
        }
    }

    type Drawn = fn(&[[f32; 2]], f32) -> f32;

    #[test]
    fn the_curves_on_screen_are_the_curves_of_the_video() {
        let points = [[0.1, 0.3], [0.4, 0.35], [0.8, 0.1]];
        for step in 0..=20_u8 {
            let x = f32::from(step) / 20.0;
            let drawn: [(ColorLineDto, Drawn); 3] = [
                (ColorLineDto::Red, ColorCurves::level),
                (ColorLineDto::HueHue, ColorCurves::around),
                (ColorLineDto::SaturationSaturation, ColorCurves::change),
            ];
            for (line, video) in drawn {
                for points in [&points[..], &points[..1], &[]] {
                    let (screen, video) = (line.value(points, x), video(points, x));
                    assert!((screen - video).abs() < 1e-5, "{line:?} {x}");
                }
            }
        }
    }

    #[test]
    fn looks_are_found_by_name_in_both_languages_and_own_ones_win() {
        let known = looks(&[]).unwrap();
        assert!(known.iter().all(|look| !look.is_own()));
        assert!(named_look(&[], " teal AND orange ").is_some());
        assert!(named_look(&[], "cine azul y naranja").is_some());
        let own = ColorLook {
            name: "Teal and orange".into(),
            base: None,
            steps: vec![full()],
        };
        let found = named_look(std::slice::from_ref(&own), "teal and orange");
        assert_eq!(found, Some(own));
        assert_eq!(named_look(&[], "nada"), None);
    }
}
