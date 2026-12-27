use super::{Message, View, send};
use crate::editor;
use crate::focus::control;
use crate::monitor::fit;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::{Color, Fill, Point, Rectangle, Renderer, Theme, Vector, mouse};

const NUDGE: f32 = 0.01;
const RING: f32 = 9.0;

struct Target {
    picture: (u32, u32),
    aim: [f32; 2],
}

impl Target {
    fn area(&self, bounds: Rectangle) -> Rectangle {
        let [wide, high] = fit(self.picture, bounds);
        let (width, height) = (bounds.width * wide, bounds.height * high);
        Rectangle {
            x: (bounds.width - width) / 2.0,
            y: (bounds.height - height) / 2.0,
            width,
            height,
        }
    }
}

impl canvas::Program<editor::Message> for Target {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<editor::Message>> {
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else {
            return None;
        };
        let (area, at) = (self.area(bounds), cursor.position_in(bounds)?);
        let place = [(at.x - area.x) / area.width, (at.y - area.y) / area.height];
        let is_inside = place.iter().all(|share| (0.0..=1.0).contains(share));
        is_inside.then(|| Action::publish(send(Message::PickedAt(place))).and_capture())
    }

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let area = self.area(bounds);
        let center = Point::new(
            area.x + self.aim[0] * area.width,
            area.y + self.aim[1] * area.height,
        );
        for (radius, color) in [(RING, Color::BLACK), (RING - 1.5, Color::WHITE)] {
            let ring = Stroke::default().with_color(color).with_width(1.5);
            frame.stroke(&Path::circle(center, radius), ring);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        (): &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::None
        }
    }
}

pub(crate) fn eyedropper<'a>(picture: (u32, u32), aim: [f32; 2]) -> View<'a> {
    let nudge = move |by: Vector| {
        let moved = [aim[0] + by.x * NUDGE, aim[1] - by.y * NUDGE];
        send(Message::Aimed(moved.map(|share| share.clamp(0.0, 1.0))))
    };
    let target = canvas::Canvas::new(Target { picture, aim });
    control(target.width(Fill).height(Fill))
        .adjust(nudge, None)
        .press(Some(send(Message::PickedAt(aim))))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::container;
    use iced_test::simulator;

    #[test]
    fn a_click_tells_the_place_in_the_picture_and_not_in_the_bars() {
        for (at, wanted) in [
            (Point::new(200.0, 50.0), Some([0.5, 0.25])),
            (Point::new(20.0, 100.0), None),
        ] {
            let area = container(eyedropper((100, 100), [0.5; 2]))
                .width(400.0)
                .height(200.0);
            let mut ui = simulator(area);
            ui.point_at(at);
            let press = mouse::Event::ButtonPressed(mouse::Button::Left);
            let _ = ui.simulate([iced::Event::Mouse(press)]);
            let found = ui.into_messages().find_map(|message| match message {
                editor::Message::Coloring(Message::PickedAt(place)) => Some(place),
                _ => None,
            });
            assert_eq!(found, wanted);
        }
    }
}
