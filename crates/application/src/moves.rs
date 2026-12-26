use crate::manual::upright;
use contracts::MoveDto;
use domain::{
    Animated, Asset, Clip, Content, Easing, EditCommand, EffectKind, Fit, Keyframe, TimeCode,
    Timeline, Transform,
};

const ZOOM: f32 = 1.15;
const PUNCH: f32 = 1.25;
const TRAVEL: TimeCode = TimeCode::from_millis(500);
const JOLT: [(f32, f32); 9] = [
    (0.03, -0.012),
    (-0.028, 0.014),
    (0.022, 0.012),
    (-0.02, -0.01),
    (0.014, -0.008),
    (-0.012, 0.006),
    (0.007, 0.004),
    (-0.004, -0.002),
    (0.002, 0.001),
];
const JOLT_ROOM: f32 = 1.06;

const fn jolt_step(count: i64) -> TimeCode {
    TimeCode::from_millis(50 * count)
}

const fn keyframe(at: TimeCode, value: f32, easing: Easing) -> Keyframe {
    Keyframe { at, value, easing }
}

fn replaced(current: &Animated, from: TimeCode, to: TimeCode, new: Vec<Keyframe>) -> Animated {
    let mut frames = new;
    if let Animated::Keyframes(old) = current {
        let outside = |frame: &&Keyframe| frame.at < from || frame.at > to;
        frames.extend(old.iter().filter(outside));
    }
    frames.sort_by_key(|frame| frame.at);
    frames.dedup_by_key(|frame| frame.at);
    Animated::Keyframes(frames)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes stay below the f32 integer limit"
)]
fn shown_size(timeline: &Timeline, clip: &Clip, assets: &[Asset]) -> [f32; 2] {
    let canvas = timeline.canvas();
    let canvas = [canvas.width as f32, canvas.height as f32];
    let picture = match &clip.content {
        Content::Shape { shape } => {
            let short = canvas[0].min(canvas[1]);
            return [
                shape.width * short / canvas[0],
                shape.height * short / canvas[1],
            ];
        }
        Content::Asset { asset_id, .. } => assets.iter().find(|asset| asset.id == *asset_id),
        _ => None,
    };
    let Some((width, height)) = picture.map(upright).filter(|size| size.0 > 0 && size.1 > 0) else {
        return [1.0, 1.0];
    };
    let ratios = [canvas[0] / width as f32, canvas[1] / height as f32];
    let is_whole = clip.transform.fit == Fit::Contain
        || clip
            .effects
            .iter()
            .any(|effect| effect.enabled && effect.kind == EffectKind::BackgroundFill);
    let factor = if is_whole {
        ratios[0].min(ratios[1])
    } else {
        ratios[0].max(ratios[1])
    };
    ratios.map(|ratio| factor / ratio)
}

fn punched(current: &Animated, at: TimeCode, frame: TimeCode) -> Animated {
    let value = current.sample(at) * PUNCH;
    if at < frame {
        return Animated::Fixed(value);
    }
    let before = at - frame;
    let mut frames = vec![keyframe(
        TimeCode::ZERO,
        current.sample(TimeCode::ZERO),
        Easing::Hold,
    )];
    if let Animated::Keyframes(old) = current {
        frames = old.iter().filter(|old| old.at < before).copied().collect();
        frames.push(keyframe(before, current.sample(before), Easing::Hold));
    }
    frames.push(keyframe(at, value, Easing::Hold));
    Animated::Keyframes(frames)
}

fn jolted(transform: &Transform, at: TimeCode) -> Transform {
    let steps = || (1_i64..).zip(JOLT);
    let end = at + jolt_step(10);
    let shaken = |current: &Animated, part: fn((f32, f32)) -> f32| {
        let mut frames = vec![keyframe(at, current.sample(at), Easing::Linear)];
        frames.extend(steps().map(|(step, by)| {
            let at = at + jolt_step(step);
            keyframe(at, current.sample(at) + part(by), Easing::Linear)
        }));
        frames.push(keyframe(end, current.sample(end), Easing::Linear));
        replaced(current, at, end, frames)
    };
    let scale = &transform.scale;
    let closer = |step: i64| {
        let at = at + jolt_step(step);
        keyframe(at, scale.sample(at) * JOLT_ROOM, Easing::Smooth)
    };
    let frames = vec![
        keyframe(at, scale.sample(at), Easing::Smooth),
        closer(1),
        closer(8),
        keyframe(end, scale.sample(end), Easing::Smooth),
    ];
    Transform {
        x: shaken(&transform.x, |(x, _)| x),
        y: shaken(&transform.y, |(_, y)| y),
        scale: replaced(scale, at, end, frames),
        ..transform.clone()
    }
}

pub(crate) fn applied(
    timeline: &Timeline,
    clip: &Clip,
    assets: &[Asset],
    style: MoveDto,
    at: TimeCode,
) -> EditCommand {
    let last = clip.duration;
    let mut transform = clip.transform.clone();
    let scale = &clip.transform.scale;
    let start = scale.sample(TimeCode::ZERO);
    let whole = |from, to| {
        Animated::Keyframes(vec![
            keyframe(TimeCode::ZERO, from, Easing::Linear),
            keyframe(last, to, Easing::Linear),
        ])
    };
    let travel = TRAVEL.min(TimeCode::from_ticks(last.ticks() / 2));
    let size = shown_size(timeline, clip, assets);
    let outside = |side: usize, at: TimeCode| 0.5 + size[side] * scale.sample(at) / 2.0;
    let entering = |current: &Animated, side: usize, sign: f32| {
        let frames = vec![
            keyframe(
                TimeCode::ZERO,
                sign * outside(side, TimeCode::ZERO),
                Easing::EaseOut,
            ),
            keyframe(travel, current.sample(travel), Easing::Linear),
        ];
        replaced(current, TimeCode::ZERO, travel, frames)
    };
    let leaving = |current: &Animated, side: usize, sign: f32| {
        let from = last - travel;
        let frames = vec![
            keyframe(from, current.sample(from), Easing::EaseIn),
            keyframe(last, sign * outside(side, last), Easing::Linear),
        ];
        replaced(current, from, last, frames)
    };
    let (x, y) = (&clip.transform.x, &clip.transform.y);
    match style {
        MoveDto::ZoomIn => transform.scale = whole(start, start * ZOOM),
        MoveDto::ZoomOut => transform.scale = whole(start * ZOOM, start),
        MoveDto::PunchIn => {
            let frame = timeline.canvas().frame_rate.frame_duration();
            transform.scale = punched(scale, at.max(TimeCode::ZERO).min(last), frame);
        }
        MoveDto::Shake => {
            let room = (last - jolt_step(10)).max(TimeCode::ZERO);
            transform = jolted(&clip.transform, at.max(TimeCode::ZERO).min(room));
        }
        MoveDto::EnterLeft => transform.x = entering(x, 0, -1.0),
        MoveDto::EnterRight => transform.x = entering(x, 0, 1.0),
        MoveDto::EnterTop => transform.y = entering(y, 1, -1.0),
        MoveDto::EnterBottom => transform.y = entering(y, 1, 1.0),
        MoveDto::LeaveLeft => transform.x = leaving(x, 0, -1.0),
        MoveDto::LeaveRight => transform.x = leaving(x, 0, 1.0),
        MoveDto::LeaveTop => transform.y = leaving(y, 1, -1.0),
        MoveDto::LeaveBottom => transform.y = leaving(y, 1, 1.0),
    }
    EditCommand::SetTransform {
        clip: clip.id,
        transform,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{Canvas, ClipId, SequenceId, Shape, ShapeKind, StyleId, Title};

    const fn ms(value: i64) -> TimeCode {
        TimeCode::from_millis(value)
    }

    fn moved(clip: &Clip, style: MoveDto, at: i64) -> Transform {
        let timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
        let EditCommand::SetTransform { transform, .. } =
            applied(&timeline, clip, &[], style, ms(at))
        else {
            panic!("a move changes the picture");
        };
        transform
    }

    fn title() -> Clip {
        let title = Title {
            text: "Hola".into(),
            style: StyleId::new("title"),
        };
        let content = Content::Title { title };
        Clip::new(ClipId::generate(), TimeCode::ZERO, ms(4000), content)
    }

    fn line() -> Clip {
        let shape = Shape {
            kind: ShapeKind::Line,
            width: 0.4,
            height: 0.01,
            roundness: 0.0,
            fill: Some([255; 3]),
            outline: None,
            fills_up: false,
        };
        let content = Content::Shape { shape };
        Clip::new(ClipId::generate(), TimeCode::ZERO, ms(4000), content)
    }

    fn near(value: &Animated, at: i64, expected: f32) -> bool {
        (value.sample(ms(at)) - expected).abs() < 1e-3
    }

    #[test]
    fn a_punch_in_jumps_at_the_playhead_and_can_be_repeated() {
        let mut clip = title();
        clip.transform = moved(&clip, MoveDto::PunchIn, 1000);
        assert!(near(&clip.transform.scale, 990, 1.0));
        assert!(near(&clip.transform.scale, 1000, 1.25));
        let again = moved(&clip, MoveDto::PunchIn, 2000).scale;
        assert!(near(&again, 500, 1.0) && near(&again, 1500, 1.25));
        assert!(near(&again, 2500, 1.5625));
    }

    #[test]
    fn a_clip_enters_from_outside_and_leaves_without_losing_the_entrance() {
        let mut clip = title();
        clip.transform = moved(&clip, MoveDto::EnterLeft, 0);
        let both = moved(&clip, MoveDto::LeaveRight, 0).x;
        assert!(near(&both, 0, -1.0) && near(&both, 500, 0.0));
        assert!(near(&both, 3500, 0.0) && near(&both, 4000, 1.0));
        assert!(both.sample(ms(100)) > -0.8);
    }

    #[test]
    fn a_shape_enters_from_just_outside_and_can_zoom_and_shake() {
        let shape = line();
        let sideways = moved(&shape, MoveDto::EnterRight, 0).x;
        let (start, end) = (sideways.sample(ms(0)), sideways.sample(ms(500)));
        assert!(start > 0.5 && start < 0.75 && end.abs() < 1e-3, "{start}");
        assert!(near(&moved(&shape, MoveDto::ZoomIn, 0).scale, 4000, 1.15));
        assert!(!near(&moved(&shape, MoveDto::Shake, 0).x, 50, 0.0));
    }

    #[test]
    fn a_jolt_ends_where_it_started_and_a_zoom_lasts_the_whole_clip() {
        let clip = title();
        let shaken = moved(&clip, MoveDto::Shake, 9000);
        assert!(shaken.x.is_valid() && near(&shaken.x, 3400, 0.0) && near(&shaken.x, 4000, 0.0));
        assert!(!near(&shaken.x, 3550, 0.0) && near(&shaken.scale, 4000, 1.0));
        let zoom = moved(&clip, MoveDto::ZoomOut, 0).scale;
        assert!(near(&zoom, 0, 1.15) && near(&zoom, 4000, 1.0));
    }
}
