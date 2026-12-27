use crate::editor::Message;
use crate::focus::control;
use crate::inspector::Group;
use crate::style;
use crate::texts::Language;
use contracts::Curve;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::widget::{Column, container, row, text};
use iced::{Color, Element, Fill, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

const HEIGHT: f32 = 140.0;
const KNOB: f32 = 6.0;
const LOWEST: f32 = -0.5;
const HIGHEST: f32 = 1.5;
const STEP: f32 = 2.0;

type Handles = [i16; 4];

struct Bezier {
    curve: Curve,
    group: Group,
}

fn place(size: Size, x: f32, y: f32) -> Point {
    let height = (HIGHEST - y) / (HIGHEST - LOWEST);
    Point::new(
        KNOB + x * (size.width - 2.0 * KNOB),
        KNOB + height * (size.height - 2.0 * KNOB),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is limited to small percentages"
)]
fn limited([x, y]: [f32; 2]) -> [i16; 2] {
    let y = y.clamp(LOWEST * 100.0, HIGHEST * 100.0);
    [x.clamp(0.0, 100.0).round() as i16, y.round() as i16]
}

fn with(mut handles: Handles, second: bool, [x, y]: [i16; 2]) -> Handles {
    let start = usize::from(second) * 2;
    handles[start] = x;
    handles[start + 1] = y;
    handles
}

fn point(handles: Handles, second: bool) -> [f32; 2] {
    let start = usize::from(second) * 2;
    [handles[start], handles[start + 1]].map(f32::from)
}

impl canvas::Program<Message> for Bezier {
    type State = Option<bool>;

    fn update(
        &self,
        held: &mut Option<bool>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        let handles = self.curve.handles();
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let at = cursor.position_in(bounds)?;
                let away = |second| {
                    let [x, y] = point(handles, second);
                    at.distance(place(bounds.size(), x / 100.0, y / 100.0))
                };
                *held = Some(away(true) < away(false));
                Some(Action::capture())
            }
            mouse::Event::CursorMoved { .. } => {
                let second = (*held)?;
                let at = cursor.position()?;
                let wide = bounds.width - 2.0 * KNOB;
                let high = bounds.height - 2.0 * KNOB;
                let x = (at.x - bounds.x - KNOB) / wide;
                let y = HIGHEST - (at.y - bounds.y - KNOB) / high * (HIGHEST - LOWEST);
                let moved = with(handles, second, limited([x * 100.0, y * 100.0]));
                Some(Action::publish(Message::CurveMoved(moved, self.group)).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                held.take()?;
                Some(Action::publish(Message::CurveAccepted(self.group)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Option<bool>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let colors = style::colors(theme);
        let size = bounds.size();
        let mut frame = Frame::new(renderer, size);
        frame.fill_rectangle(Point::ORIGIN, size, colors.background);
        for level in [0.0, 1.0] {
            let line = place(size, 0.0, level);
            let wide = Size::new(size.width - 2.0 * KNOB, 1.0);
            frame.fill_rectangle(line, wide, colors.line);
        }
        let shape = Path::new(|path| {
            path.move_to(place(size, 0.0, self.curve.ease(0.0)));
            for step in 1..=80_u8 {
                let x = f32::from(step) / 80.0;
                path.line_to(place(size, x, self.curve.ease(x)));
            }
        });
        let stroke = Stroke::default().with_color(colors.text);
        frame.stroke(&shape, stroke.with_width(2.0));
        let handles = self.curve.handles();
        for (second, anchor) in [(false, 0.0), (true, 1.0)] {
            let [x, y] = point(handles, second);
            let knob = place(size, x / 100.0, y / 100.0);
            let arm = Path::line(place(size, anchor, anchor), knob);
            let thin = Stroke::default().with_color(colors.muted);
            frame.stroke(&arm, thin.with_width(1.0));
            frame.fill(&Path::circle(knob, KNOB), Color::WHITE);
            let edge = Stroke::default().with_color(colors.background);
            frame.stroke(&Path::circle(knob, KNOB), edge.with_width(1.5));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &Option<bool>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if held.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

pub(crate) fn editor<'a>(curve: Curve, group: Group, language: Language) -> Element<'a, Message> {
    let handles = curve.handles();
    let handle = |label: &str, second: bool| {
        let [x, y] = point(handles, second);
        let nudge = move |by: Vector| {
            let moved = limited([x + by.x * STEP, y + by.y * STEP]);
            Message::CurveMoved(with(handles, second, moved), group)
        };
        let shown = text(format!("{label}: {x:.0}, {y:.0}")).size(12);
        control(container(shown).padding([4, 8]).style(style::panel))
            .adjust(nudge, Some(Message::CurveAccepted(group)))
    };
    let shape = canvas::Canvas::new(Bezier { curve, group })
        .width(Fill)
        .height(HEIGHT);
    Column::new()
        .push(shape)
        .push(
            row![
                handle(language.pick("Salida", "Leaving"), false),
                handle(language.pick("Llegada", "Arriving"), true),
            ]
            .spacing(6),
        )
        .push(
            text(language.pick(
                "Arrastra los dos puntos, o elige uno con Tab y muévelo con las flechas.",
                "Drag the two points, or choose one with Tab and move it with the arrows.",
            ))
            .size(11)
            .style(style::muted),
        )
        .spacing(6)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_handle_is_dragged_with_the_mouse_and_accepted_on_release() {
        let area = container(editor(Curve::Linear, Group::Picture, Language::English)).width(212.0);
        let mut ui = simulator(area);
        let size = Size::new(212.0, HEIGHT);
        for (event, at) in [
            (
                mouse::Event::ButtonPressed(mouse::Button::Left),
                place(size, 0.33, 0.33),
            ),
            (
                mouse::Event::CursorMoved {
                    position: Point::ORIGIN,
                },
                place(size, 0.5, 0.0),
            ),
            (
                mouse::Event::ButtonReleased(mouse::Button::Left),
                place(size, 0.5, 0.0),
            ),
        ] {
            ui.point_at(at);
            let _ = ui.simulate([iced::Event::Mouse(event)]);
        }
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(
            messages[..],
            [
                Message::CurveMoved([50, 0, 67, 67], Group::Picture),
                Message::CurveAccepted(Group::Picture)
            ]
        ));
    }

    #[test]
    fn a_handle_stays_inside_the_time_and_the_drawing() {
        assert_eq!(limited([140.0, 500.0]), [100, 150]);
        assert_eq!(limited([-3.0, -80.0]), [0, -50]);
        assert_eq!(with([1, 2, 3, 4], true, [7, 8]), [1, 2, 7, 8]);
    }
}
