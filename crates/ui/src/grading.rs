use crate::editor::Message;
use crate::focus::control;
use crate::style::{self, Colors};
use contracts::ColorDto;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::widget::{Row, space, stack};
use iced::{
    Color, Element, Fill, FillPortion, Point, Rectangle, Renderer, Size, Theme, Vector, mouse,
};
use std::f32::consts::TAU;

const WHEEL: f32 = 84.0;
const CURVE_HEIGHT: f32 = 120.0;
const REACH: f32 = 0.25;
const LIFT: f32 = 0.5;
const KNOB: f32 = 5.0;
const PHASES: [f32; 3] = [0.0, TAU / 3.0, 2.0 * TAU / 3.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Shadows,
    Midtones,
    Highlights,
}

impl Tone {
    const fn of(self, color: &mut ColorDto) -> &mut [f32; 3] {
        match self {
            Self::Shadows => &mut color.shadow_tint,
            Self::Midtones => &mut color.midtone_tint,
            Self::Highlights => &mut color.highlight_tint,
        }
    }
}

struct Wheel<F> {
    tint: [f32; 3],
    changed: F,
    settled: Message,
}

struct Curve {
    color: ColorDto,
}

pub(crate) fn wheel<'a>(tone: Tone, color: ColorDto) -> Element<'a, Message> {
    let changed = move |tint, is_final: bool| {
        let mut color = color;
        *tone.of(&mut color) = tint;
        if is_final {
            Message::ColorChosen(color)
        } else {
            Message::ColorMoved(color)
        }
    };
    let mut current = color;
    tint_wheel(*tone.of(&mut current), changed, Message::ColorAccepted)
}

pub(crate) fn tint_wheel<'a>(
    current: [f32; 3],
    changed: impl Fn([f32; 3], bool) -> Message + Clone + 'a,
    settled: Message,
) -> Element<'a, Message> {
    let nudged = changed.clone();
    let nudge = move |by: Vector| nudged(tint(position(current) + by * 0.02), false);
    let wheel = canvas::Canvas::new(Wheel {
        tint: current,
        changed,
        settled: settled.clone(),
    });
    control(wheel.width(WHEEL).height(WHEEL))
        .adjust(nudge, Some(settled))
        .into()
}

pub(crate) fn curve<'a>(color: ColorDto) -> Element<'a, Message> {
    let points = LEVELS
        .iter()
        .enumerate()
        .fold(Row::new(), |row, (index, _)| {
            let nudge = move |by: Vector| {
                let mut color = color;
                let lifted = color.curve[index] + (by.x + by.y) * 0.01;
                color.curve[index] = lifted.clamp(-LIFT, LIFT);
                Message::ColorMoved(color)
            };
            let is_edge = index == 0 || index + 1 == LEVELS.len();
            let area = space()
                .width(FillPortion(if is_edge { 1 } else { 2 }))
                .height(CURVE_HEIGHT);
            row.push(control(area).adjust(nudge, Some(Message::ColorAccepted)))
        });
    let curve = canvas::Canvas::new(Curve { color })
        .width(Fill)
        .height(CURVE_HEIGHT);
    stack![curve, points].into()
}

fn tint(at: Vector) -> [f32; 3] {
    let length = at.x.hypot(at.y);
    let limit = length.max(1.0);
    PHASES.map(|phase| (at.x * phase.cos() + at.y * phase.sin()) / limit * REACH)
}

fn position(tint: [f32; 3]) -> Vector {
    let sum = |part: fn(f32) -> f32| -> f32 {
        let parts = tint.iter().zip(PHASES);
        parts.map(|(value, phase)| value * part(phase)).sum::<f32>() * 2.0 / 3.0 / REACH
    };
    Vector::new(sum(f32::cos), sum(f32::sin))
}

fn offset_at(curve: &[f32; 5], level: f32) -> f32 {
    let steps = [0.0, 1.0, 2.0, 3.0];
    let position = level.clamp(0.0, 1.0) * 4.0;
    for (pair, start) in curve.windows(2).zip(steps) {
        if position < start + 1.0 {
            let step = position - start;
            return pair[0] + (pair[1] - pair[0]) * step * step * (3.0 - 2.0 * step);
        }
    }
    curve[4]
}

fn drag<T>(
    held: &mut Option<T>,
    event: &Event,
    (cursor, bounds): (mouse::Cursor, Rectangle),
    grab: impl FnOnce(Point) -> T,
    change: impl FnOnce(&T, Point) -> Message,
    reset: impl FnOnce(Point) -> Message,
    settled: Message,
) -> Option<Action<Message>> {
    let Event::Mouse(event) = event else {
        return None;
    };
    let inside = cursor.position_in(bounds);
    let moved = |held: &T| {
        let at = cursor.position()?;
        let at = Point::new(at.x - bounds.x, at.y - bounds.y);
        Some(Action::publish(change(held, at)).and_capture())
    };
    match event {
        mouse::Event::ButtonPressed(mouse::Button::Left) => {
            *held = Some(grab(inside?));
            moved(held.as_ref()?)
        }
        mouse::Event::ButtonPressed(mouse::Button::Right) => {
            Some(Action::publish(reset(inside?)).and_capture())
        }
        mouse::Event::CursorMoved { .. } => moved(held.as_ref()?),
        mouse::Event::ButtonReleased(mouse::Button::Left) => {
            held.take()?;
            Some(Action::publish(settled).and_capture())
        }
        _ => None,
    }
}

fn knob(frame: &mut Frame, at: Point, colors: &Colors) {
    let shape = Path::circle(at, KNOB);
    frame.fill(&shape, Color::WHITE);
    let edge = Stroke::default().with_color(colors.background);
    frame.stroke(&shape, edge.with_width(1.5));
}

impl<F: Fn([f32; 3], bool) -> Message> canvas::Program<Message> for Wheel<F> {
    type State = Option<()>;

    fn update(
        &self,
        held: &mut Option<()>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let radius = WHEEL / 2.0 - KNOB;
        let from_center =
            |at: Point| Vector::new(at.x - WHEEL / 2.0, WHEEL / 2.0 - at.y) * (1.0 / radius);
        drag(
            held,
            event,
            (cursor, bounds),
            |_| (),
            |(), at| (self.changed)(tint(from_center(at)), false),
            |_| (self.changed)([0.0; 3], true),
            self.settled.clone(),
        )
    }

    fn draw(
        &self,
        _: &Option<()>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let colors = style::colors(theme);
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        let radius = WHEEL / 2.0 - KNOB;
        let parts = 36_u8;
        for part in 0..parts {
            let angle = |part: u8| f32::from(part) / f32::from(parts) * TAU;
            let on_edge = |part: u8| {
                let angle = angle(part);
                Point::new(
                    center.x + radius * angle.cos(),
                    center.y - radius * angle.sin(),
                )
            };
            let slice = Path::new(|path| {
                path.move_to(center);
                path.line_to(on_edge(part));
                path.line_to(on_edge(part + 1));
                path.close();
            });
            let [red, green, blue] = PHASES.map(|phase| 0.5 + 0.5 * (angle(part) - phase).cos());
            frame.fill(&slice, Color::from_rgb(red, green, blue));
        }
        frame.fill(&Path::circle(center, radius - 5.0), colors.raised);
        let at = position(self.tint) * radius;
        knob(
            &mut frame,
            Point::new(center.x + at.x, center.y - at.y),
            colors,
        );
        vec![frame.into_geometry()]
    }
}

impl Curve {
    fn place(&self, size: Size, level: f32) -> Point {
        let shown = (level + offset_at(&self.color.curve, level)).clamp(0.0, 1.0);
        Point::new(
            KNOB + level * (size.width - 2.0 * KNOB),
            KNOB + (1.0 - shown) * (size.height - 2.0 * KNOB),
        )
    }
}

const LEVELS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

fn nearest(x: f32, width: f32) -> usize {
    let level = (x - KNOB) / (width - 2.0 * KNOB);
    let distance = |index: &usize| (LEVELS[*index] - level).abs();
    (0..LEVELS.len())
        .min_by(|first, second| distance(first).total_cmp(&distance(second)))
        .unwrap_or(0)
}

impl canvas::Program<Message> for Curve {
    type State = Option<usize>;

    fn update(
        &self,
        held: &mut Option<usize>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let with = |index: usize, value: f32| {
            let mut color = self.color;
            color.curve[index] = value;
            color
        };
        drag(
            held,
            event,
            (cursor, bounds),
            |at| nearest(at.x, bounds.width),
            |index, at| {
                let shown = 1.0 - (at.y - KNOB) / (bounds.height - 2.0 * KNOB);
                let offset = shown.clamp(0.0, 1.0) - LEVELS[*index];
                Message::ColorMoved(with(*index, offset.clamp(-LIFT, LIFT)))
            },
            |at| Message::ColorChosen(with(nearest(at.x, bounds.width), 0.0)),
            Message::ColorAccepted,
        )
    }

    fn draw(
        &self,
        _: &Option<usize>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let colors = style::colors(theme);
        let size = bounds.size();
        let mut frame = Frame::new(renderer, size);
        frame.fill_rectangle(Point::ORIGIN, size, colors.background);
        for level in LEVELS {
            let x = KNOB + level * (size.width - 2.0 * KNOB);
            let y = KNOB + level * (size.height - 2.0 * KNOB);
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(1.0, size.height), colors.line);
            frame.fill_rectangle(Point::new(0.0, y), Size::new(size.width, 1.0), colors.line);
        }
        let line = Path::new(|path| {
            path.move_to(self.place(size, 0.0));
            for step in 1..=64_u8 {
                path.line_to(self.place(size, f32::from(step) / 64.0));
            }
        });
        let stroke = Stroke::default().with_color(colors.text).with_width(1.5);
        frame.stroke(&line, stroke);
        for level in LEVELS {
            knob(&mut frame, self.place(size, level), colors);
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_wheel_position_and_its_tint_match_and_keep_the_brightness() {
        for at in [
            Vector::new(0.0, 0.0),
            Vector::new(0.6, -0.3),
            Vector::new(-0.2, 0.9),
        ] {
            let tint = tint(at);
            assert!(tint.iter().sum::<f32>().abs() < 1e-5);
            let back = position(tint);
            assert!((back.x - at.x).abs() < 1e-4 && (back.y - at.y).abs() < 1e-4);
        }
        let outside = position(tint(Vector::new(3.0, 4.0)));
        assert!((outside.x.hypot(outside.y) - 1.0).abs() < 1e-4);
        assert!(tint(Vector::new(1.0, 0.0))[0] > 0.2);
    }

    #[test]
    fn dragging_the_curve_lifts_one_point_and_right_click_restores_it() {
        let mut color = ColorDto::default();
        color.curve[2] = 0.2;
        assert!((offset_at(&color.curve, 0.5) - 0.2).abs() < 1e-5);
        let mut screen = simulator(curve(color));
        let size = 1024.0;
        screen.point_at(Point::new(size / 4.0, 10.0));
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            screen.simulate([Event::Mouse(event)]);
        }
        screen.point_at(Point::new(size / 2.0, 10.0));
        screen.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        let messages: Vec<_> = screen.into_messages().collect();
        assert!(matches!(
            messages[..],
            [Message::ColorMoved(moved), Message::ColorAccepted, Message::ColorChosen(restored)]
                if moved.curve[1] > 0.3 && restored == ColorDto::default()
        ));
    }
}
