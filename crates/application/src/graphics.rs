use crate::manual::{find, place_above, title};
use crate::mapping::graphics::{graphic_from, motion_from, shape_from};
use crate::mapping::invalid;
use contracts::{ReadyGraphicDto, Result, ShapeDto, ShapeKindDto, TimelineCommandDto};
use domain::{
    Animated, Clip, Content, Count, EditCommand, Graphic, Motion, MotionKind, Shape, TextAlign,
    TextBox, TextStyle, TimeCode, Timeline,
};

const TITLE_HEIGHT: f32 = 0.17;
const LOWER_THIRD_HEIGHT: f32 = 0.62;
const LOWER_THIRD: TimeCode = TimeCode::from_millis(4000);
const ENTRANCE: TimeCode = TimeCode::from_millis(500);
const COUNT_UP: TimeCode = TimeCode::from_millis(3000);
const CREDITS_START: i64 = 4000;
const CREDITS_LINE: i64 = 700;
const BAR_THICKNESS: f32 = 0.014;
const MINUTE: i32 = 60;
const LONGEST_COUNTDOWN: i32 = 3600;
const WHOLE_WIDTH: f32 = 0.98;

pub(crate) const fn owns(request: &TimelineCommandDto) -> bool {
    matches!(
        request,
        TimelineCommandDto::SetGraphic { .. }
            | TimelineCommandDto::SetMotion { .. }
            | TimelineCommandDto::SetShape { .. }
            | TimelineCommandDto::PlaceShape { .. }
            | TimelineCommandDto::PlaceGraphic { .. }
    )
}

pub(crate) fn commands(
    request: TimelineCommandDto,
    timeline: &Timeline,
) -> Result<Vec<EditCommand>> {
    let single = match request {
        TimelineCommandDto::SetGraphic { clip, graphic } => {
            let (_, found) = find(timeline, clip)?;
            EditCommand::SetGraphic {
                clip: found.id,
                graphic: graphic_from(graphic, found.graphic.run),
            }
        }
        TimelineCommandDto::SetMotion {
            clip,
            entrance,
            exit,
            whole_track,
        } => {
            let (track, chosen) = find(timeline, clip)?;
            let moved = track
                .clips
                .iter()
                .filter(|clip| whole_track || clip.id == chosen.id);
            return Ok(moved
                .map(|clip| EditCommand::SetGraphic {
                    clip: clip.id,
                    graphic: Graphic {
                        entrance: entrance.map(motion_from),
                        exit: exit.map(motion_from),
                        ..clip.graphic.clone()
                    },
                })
                .collect());
        }
        TimelineCommandDto::SetShape { clip, shape } => EditCommand::SetShape {
            clip: find(timeline, clip)?.1.id,
            shape: shape_from(shape),
        },
        TimelineCommandDto::PlaceShape {
            shape,
            at_ticks,
            duration_ticks,
        } => {
            let content = Content::Shape {
                shape: shape_from(shape),
            };
            let range = (
                TimeCode::from_ticks(at_ticks),
                TimeCode::from_ticks(duration_ticks),
            );
            return Ok(place_above(timeline, content, range));
        }
        TimelineCommandDto::PlaceGraphic { graphic, at_ticks } => {
            return ready(timeline, graphic, TimeCode::from_ticks(at_ticks));
        }
        other => unreachable!("{other:?} is not a graphic"),
    };
    Ok(vec![single])
}

fn placed(
    timeline: &Timeline,
    content: Content,
    range: (TimeCode, TimeCode),
    change: impl Fn(&mut Clip),
) -> Vec<EditCommand> {
    let mut commands = place_above(timeline, content, range);
    for command in &mut commands {
        if let EditCommand::AddClips { clips, .. } = command {
            for (_, clip) in clips {
                change(clip);
            }
        }
    }
    commands
}

fn ready(timeline: &Timeline, graphic: ReadyGraphicDto, at: TimeCode) -> Result<Vec<EditCommand>> {
    let usual = timeline.text_style();
    match graphic {
        ReadyGraphicDto::LowerThird { name, role } => {
            let text = format!("{}\n{}", name.trim(), role.trim());
            let text = written(text.trim())?;
            let own = lower_third(usual);
            Ok(placed(timeline, text, (at, LOWER_THIRD), |clip| {
                clip.graphic = own.clone();
                clip.transform.y = Animated::Fixed(LOWER_THIRD_HEIGHT - TITLE_HEIGHT);
            }))
        }
        ReadyGraphicDto::Credits { text } => {
            let text = text.trim();
            let lines = i64::try_from(text.lines().count()).unwrap_or(0);
            let length = TimeCode::from_millis(CREDITS_START + CREDITS_LINE * lines);
            let own = credits(usual);
            Ok(placed(timeline, written(text)?, (at, length), |clip| {
                clip.graphic = own.clone();
            }))
        }
        ReadyGraphicDto::Counter { from, to } => {
            let length = if from > to {
                let seconds = i64::from(from.saturating_sub(to).min(LONGEST_COUNTDOWN)) + 1;
                TimeCode::from_millis(seconds * 1000)
            } else {
                COUNT_UP
            };
            let own = counter(usual, from, to);
            let text = title(domain::COUNT_PLACE.into());
            Ok(placed(timeline, text, (at, length), |clip| {
                clip.graphic = own.clone();
                clip.transform.y = Animated::Fixed(0.5 - TITLE_HEIGHT);
            }))
        }
        ReadyGraphicDto::ProgressBar => progress_bar(timeline),
    }
}

fn written(text: &str) -> Result<Content> {
    if text.is_empty() {
        return Err(invalid("the text is empty"));
    }
    Ok(title(text.into()))
}

fn lower_third(usual: &TextStyle) -> Graphic {
    let moving = |kind| {
        Some(Motion {
            kind,
            duration: ENTRANCE,
        })
    };
    Graphic {
        design: Some(Box::new(TextStyle {
            size: 0.7,
            align: TextAlign::Left,
            rest_size: 0.6,
            outline_width: 0.0,
            background: Some(TextBox {
                color: [0; 3],
                opacity: 0.75,
                padding: 0.4,
                roundness: 0.2,
            }),
            ..usual.clone()
        })),
        entrance: moving(MotionKind::SlideRight),
        exit: moving(MotionKind::SlideLeft),
        ..Graphic::default()
    }
}

fn credits(usual: &TextStyle) -> Graphic {
    Graphic {
        design: Some(Box::new(TextStyle {
            size: 0.55,
            align: TextAlign::Center,
            line_spacing: 1.3,
            rest_size: 1.0,
            background: None,
            ..usual.clone()
        })),
        rolls: true,
        ..Graphic::default()
    }
}

fn counter(usual: &TextStyle, from: i32, to: i32) -> Graphic {
    Graphic {
        design: Some(Box::new(TextStyle {
            size: 2.2,
            ..usual.clone()
        })),
        count: Some(Count {
            from,
            to,
            clock: from > to && from >= MINUTE,
        }),
        ..Graphic::default()
    }
}

fn whole_width((width, height): (u32, u32)) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "canvas sizes are small positive integers"
    )]
    let ratio = width as f32 / width.min(height).max(1) as f32;
    ratio
}

fn progress_bar(timeline: &Timeline) -> Result<Vec<EditCommand>> {
    let length = timeline.duration();
    if length <= TimeCode::ZERO {
        return Err(invalid("the timeline is empty"));
    }
    let canvas = (timeline.canvas().width, timeline.canvas().height);
    let bar = ShapeDto {
        width: whole_width(canvas),
        height: BAR_THICKNESS,
        fill: Some(timeline.text_style().accent),
        fills_up: true,
        ..ShapeDto::new(ShapeKindDto::Rectangle)
    };
    let content = Content::Shape {
        shape: shape_from(bar),
    };
    let edge = BAR_THICKNESS / 2.0 / whole_width((canvas.1, canvas.0));
    let whole = (TimeCode::ZERO, length);
    Ok(placed(timeline, content, whole, |clip| {
        clip.transform.y = Animated::Fixed(0.5 - edge);
    }))
}

pub(crate) fn reframed(shape: &Shape, from: (u32, u32), to: (u32, u32)) -> Option<Shape> {
    let (before, after) = (whole_width(from), whole_width(to));
    let spans = shape.width >= before * WHOLE_WIDTH && from != to;
    spans.then(|| Shape {
        width: (shape.width / before * after).min(*Shape::SIZES.end()),
        ..shape.clone()
    })
}
