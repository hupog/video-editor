use super::{View, hint};
use crate::editor::Message;
use crate::focus::control;
use crate::style;
use crate::texts::Language;
use contracts::ColorLineDto;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::widget::{Column, Row, container, text};
use iced::{Color, Fill, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

const HEIGHT: f32 = 140.0;
const KNOB: f32 = 5.0;
const NEAR: f32 = 12.0;
const GAP: f32 = 0.01;
const NUDGE: f32 = 0.01;

type Points = Vec<[f32; 2]>;

struct Lines<F> {
    line: ColorLineDto,
    points: Points,
    changed: F,
    settled: Message,
}

const fn lowest(line: ColorLineDto) -> f32 {
    if line.is_tone() { 0.0 } else { -1.0 }
}

fn place(line: ColorLineDto, size: Size, [x, y]: [f32; 2]) -> Point {
    let height = (1.0 - y) / (1.0 - lowest(line));
    Point::new(
        KNOB + x * (size.width - 2.0 * KNOB),
        KNOB + height * (size.height - 2.0 * KNOB),
    )
}

fn value(line: ColorLineDto, size: Size, at: Point) -> [f32; 2] {
    let x = (at.x - KNOB) / (size.width - 2.0 * KNOB);
    let y = 1.0 - (at.y - KNOB) / (size.height - 2.0 * KNOB) * (1.0 - lowest(line));
    [x.clamp(0.0, 1.0), y.clamp(lowest(line), 1.0)]
}

fn moved(line: ColorLineDto, mut points: Points, index: usize, [x, y]: [f32; 2]) -> Points {
    let before = index
        .checked_sub(1)
        .map_or(0.0, |before| points[before][0] + GAP);
    let after = points.get(index + 1).map_or(1.0, |after| after[0] - GAP);
    points[index] = [
        x.clamp(before.min(after), after.max(before)),
        y.clamp(lowest(line), 1.0),
    ];
    points
}

fn added(mut points: Points, point: [f32; 2]) -> Option<(Points, usize)> {
    if points.len() >= ColorLineDto::MOST_POINTS {
        return None;
    }
    let index = points.partition_point(|own| own[0] <= point[0]);
    let is_near = |own: &[f32; 2]| (own[0] - point[0]).abs() < GAP;
    if points.iter().any(is_near) {
        return None;
    }
    points.insert(index, point);
    Some((points, index))
}

fn widest(line: ColorLineDto, points: &[[f32; 2]]) -> [f32; 2] {
    let edges = std::iter::once(0.0)
        .chain(points.iter().map(|point| point[0]))
        .chain([1.0]);
    let edges: Vec<_> = edges.collect();
    let gaps = edges.windows(2).map(|pair| (pair[1] - pair[0], pair));
    let widest = gaps.max_by(|one, other| one.0.total_cmp(&other.0));
    let x = widest.map_or(0.5, |(_, pair)| f32::midpoint(pair[0], pair[1]));
    [x, line.value(points, x)]
}

impl<F: Fn(Points, bool) -> Message> Lines<F> {
    fn at(&self, size: Size, at: Point) -> Option<usize> {
        let away = |index: &usize| at.distance(place(self.line, size, self.points[*index]));
        (0..self.points.len())
            .filter(|index| away(index) <= NEAR)
            .min_by(|one, other| away(one).total_cmp(&away(other)))
    }
}

impl<F: Fn(Points, bool) -> Message> canvas::Program<Message> for Lines<F> {
    type State = Option<usize>;

    fn update(
        &self,
        held: &mut Option<usize>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        let size = bounds.size();
        let send = |points, is_final| {
            Some(Action::publish((self.changed)(points, is_final)).and_capture())
        };
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let at = cursor.position_in(bounds)?;
                if let Some(index) = self.at(size, at) {
                    *held = Some(index);
                    return Some(Action::capture());
                }
                let point = value(self.line, size, at);
                let (points, index) = added(self.points.clone(), point)?;
                *held = Some(index);
                send(points, false)
            }
            mouse::Event::ButtonPressed(mouse::Button::Right) => {
                let index = self.at(size, cursor.position_in(bounds)?)?;
                let mut points = self.points.clone();
                points.remove(index);
                send(points, true)
            }
            mouse::Event::CursorMoved { .. } => {
                let index = held.filter(|index| *index < self.points.len())?;
                let at = cursor.position()?;
                let at = Point::new(at.x - bounds.x, at.y - bounds.y);
                let point = value(self.line, size, at);
                send(moved(self.line, self.points.clone(), index, point), false)
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                held.take()?;
                Some(Action::publish(self.settled.clone()).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Option<usize>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let (colors, size) = (style::colors(theme), bounds.size());
        let mut frame = Frame::new(renderer, size);
        frame.fill_rectangle(Point::ORIGIN, size, colors.background);
        if self.line.goes_by_hue() {
            for part in 0..48_u8 {
                let hue = f32::from(part) / 48.0;
                let start = place(self.line, size, [hue, 0.0]);
                let part = Size::new((size.width - 2.0 * KNOB) / 48.0 + 0.5, 6.0);
                frame.fill_rectangle(Point::new(start.x, size.height - 6.0), part, pure(hue));
            }
        }
        for quarter in 0..=4_u8 {
            let share = f32::from(quarter) / 4.0;
            let x = KNOB + share * (size.width - 2.0 * KNOB);
            let y = KNOB + share * (size.height - 2.0 * KNOB);
            frame.fill_rectangle(Point::new(x, 0.0), Size::new(1.0, size.height), colors.line);
            frame.fill_rectangle(Point::new(0.0, y), Size::new(size.width, 1.0), colors.line);
        }
        let drawn = |x: f32| place(self.line, size, [x, self.line.value(&self.points, x)]);
        let shape = Path::new(|path| {
            path.move_to(drawn(0.0));
            for step in 1..=100_u8 {
                path.line_to(drawn(f32::from(step) / 100.0));
            }
        });
        let color = match self.line {
            ColorLineDto::Red => Color::from_rgb(0.95, 0.35, 0.35),
            ColorLineDto::Green => Color::from_rgb(0.3, 0.8, 0.4),
            ColorLineDto::Blue => Color::from_rgb(0.4, 0.6, 1.0),
            _ => colors.text,
        };
        frame.stroke(&shape, Stroke::default().with_color(color).with_width(1.5));
        for point in &self.points {
            let knob = Path::circle(place(self.line, size, *point), KNOB);
            frame.fill(&knob, Color::WHITE);
            let edge = Stroke::default().with_color(colors.background);
            frame.stroke(&knob, edge.with_width(1.5));
        }
        vec![frame.into_geometry()]
    }
}

fn pure(hue: f32) -> Color {
    let part = |shift: f32| {
        let away = ((hue + shift).fract() * 6.0 - 3.0).abs() - 1.0;
        away.clamp(0.0, 1.0)
    };
    Color::from_rgb(part(0.0), part(2.0 / 3.0), part(1.0 / 3.0))
}

pub(super) fn editor<'a>(
    line: ColorLineDto,
    points: Points,
    changed: impl Fn(Points, bool) -> Message + Clone + 'a,
    settled: Message,
    language: Language,
) -> View<'a> {
    let handles = points.iter().copied().enumerate().map(|(index, [x, y])| {
        let shown = text(format!("{:.0}, {:.0}", x * 100.0, y * 100.0)).size(11);
        let (known, send) = (points.clone(), changed.clone());
        let nudge = move |by: Vector| {
            let point = [x + by.x * NUDGE, y + by.y * NUDGE];
            send(moved(line, known.clone(), index, point), false)
        };
        let mut left = points.clone();
        left.remove(index);
        control(container(shown).padding([3, 6]).style(style::panel))
            .adjust(nudge, Some(settled.clone()))
            .press(Some(changed(left, true)))
            .into()
    });
    let handles: Vec<View<'a>> = handles.collect();
    let more =
        added(points.clone(), widest(line, &points)).map(|(points, _)| changed(points, true));
    let add = crate::focus::button(text(language.pick("+ Punto", "+ Point")).size(11))
        .padding([3, 6])
        .style(style::quiet)
        .on_press_maybe(more);
    let reset = crate::focus::button(text(language.pick("Quitar", "Clear")).size(11))
        .padding([3, 6])
        .style(style::quiet)
        .on_press_maybe((!points.is_empty()).then(|| changed(Vec::new(), true)));
    let shape = canvas::Canvas::new(Lines {
        line,
        points,
        changed,
        settled,
    });
    Column::new()
        .push(shape.width(Fill).height(HEIGHT))
        .push(
            Row::new()
                .extend(handles)
                .push(add)
                .push(reset)
                .spacing(4)
                .wrap(),
        )
        .push(hint(language.pick(
            "Haz clic para poner un punto y arrástralo; clic derecho lo quita. Con Tab eliges uno, las flechas lo mueven e Intro lo quita.",
            "Click to add a point and drag it; right click removes it. Tab chooses one, the arrows move it and Enter removes it.",
        )))
        .spacing(6)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_stay_in_order_inside_the_drawing() {
        let line = ColorLineDto::Red;
        let points = vec![[0.2, 0.2], [0.5, 0.5], [0.8, 0.8]];
        let far = moved(line, points.clone(), 1, [0.9, 3.0]);
        assert!((far[1][0] - 0.79).abs() < 1e-5 && (far[1][1] - 1.0).abs() < 1e-5);
        let low = moved(line, points.clone(), 0, [-1.0, -1.0]);
        assert_eq!(low[0], [0.0, 0.0]);
        let low = moved(ColorLineDto::HueHue, points.clone(), 0, [0.1, -3.0]);
        assert_eq!(low[0], [0.1, -1.0]);
        let (more, index) = added(points.clone(), [0.6, 0.1]).unwrap();
        assert_eq!((more.len(), index), (4, 2));
        assert_eq!(added(points, [0.5, 0.9]), None);
    }

    #[test]
    fn a_new_point_goes_to_the_widest_gap_on_the_curve() {
        let [x, y] = widest(ColorLineDto::Light, &[]);
        assert!((x - 0.5).abs() < 1e-5 && (y - 0.5).abs() < 1e-5);
        let [x, _] = widest(ColorLineDto::HueLight, &[[0.2, 0.0], [0.4, 0.0]]);
        assert!((x - 0.7).abs() < 1e-5);
    }

    #[test]
    fn a_place_on_the_drawing_is_its_value() {
        let size = Size::new(300.0, HEIGHT);
        for line in [ColorLineDto::Blue, ColorLineDto::HueSaturation] {
            let there = value(line, size, place(line, size, [0.3, 0.4]));
            assert!((there[0] - 0.3).abs() < 1e-5 && (there[1] - 0.4).abs() < 1e-5);
        }
        assert_eq!(pure(0.0), Color::from_rgb(1.0, 0.0, 0.0));
    }
}
