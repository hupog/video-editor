mod control;
mod scan;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
mod widgets;

pub(crate) use control::control;
pub(crate) use scan::{DIALOG, MENU};
pub(crate) use widgets::{button, slider};

use crate::style;
use control::{direction, is_menu_key};
use iced::advanced::widget::operation::Operation;
use iced::advanced::widget::{Tree, operate, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{Container, Id, container};
use iced::{
    Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Task, Theme, Vector, mouse,
    touch, window,
};
use scan::{Reveal, Scan};

const REACH: f32 = 160.0;
const RING: f32 = 2.0;
const THIN: f32 = 20.0;
const ROUND: f32 = 4.0;

pub(crate) fn choices<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    container(content).id(scan::CHOICES)
}

pub(crate) fn reveal<Message: Send + 'static>(id: Id, top: f32, height: f32) -> Task<Message> {
    operate(Reveal { id, top, height })
}

pub(crate) fn scope<'a, Message: 'a>(
    screen: &'static str,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Scope {
        screen,
        content: content.into(),
    })
}

struct Scope<'a, Message> {
    screen: &'static str,
    content: Element<'a, Message>,
}

#[derive(Default)]
struct State {
    screen: &'static str,
    by_keyboard: bool,
    last: Option<Rectangle>,
    left: bool,
    behind: Option<Behind>,
    ring: Option<(Rectangle, Option<Rectangle>)>,
}

#[derive(Clone, Copy)]
struct Behind {
    focused: Option<Rectangle>,
}

struct Page<'a, 'b, Message> {
    content: &'a mut Element<'b, Message>,
    tree: &'a mut Tree,
    layout: Layout<'a>,
    renderer: &'a Renderer,
}

impl<Message> Page<'_, '_, Message> {
    fn run(&mut self, operation: &mut dyn Operation) {
        let content = self.content.as_widget_mut();
        content.operate(self.tree, self.layout, self.renderer, operation);
    }

    fn scan(&mut self) -> Scan {
        let mut scan = Scan::default();
        self.run(&mut scan);
        scan
    }

    fn focus(&mut self, scan: &Scan, wanted: Option<usize>) -> Scan {
        self.run(&mut scan.place(wanted));
        self.scan()
    }
}

impl State {
    fn settle<Message>(&mut self, page: &mut Page<'_, '_, Message>) -> Scan {
        let mut scan = page.scan();
        let focused = scan.focused().map(|target| target.seen);
        match (self.behind, focused) {
            (None, _) if scan.has_dialog() => {
                let focused = focused.or(self.last.filter(|_| !self.left));
                self.behind = Some(Behind { focused });
                let first = scan.first().filter(|_| self.by_keyboard);
                scan = page.focus(&scan, first);
            }
            (Some(behind), _) if !scan.has_dialog() => {
                self.behind = None;
                if let Some(place) = behind.focused.filter(|_| self.by_keyboard) {
                    let back = scan.nearest(place, f32::INFINITY);
                    scan = page.focus(&scan, back);
                }
            }
            (_, None) if self.by_keyboard && !self.left => {
                if let Some(place) = self.last {
                    if scan.has_at(place) {
                        self.left = true;
                    } else if let Some(near) = scan.nearest(place, REACH) {
                        scan = page.focus(&scan, Some(near));
                    }
                }
            }
            _ => {}
        }
        self.remember(&scan);
        scan
    }

    fn remember(&mut self, scan: &Scan) {
        let focused = scan.focused();
        self.ring = focused.map(|target| (target.seen, target.clip));
        if let Some(target) = focused {
            self.last = Some(target.seen);
            self.left = false;
        }
    }

    fn key<Message>(
        &mut self,
        page: &mut Page<'_, '_, Message>,
        key: &Key,
        modifiers: Modifiers,
    ) -> Heard {
        let scan = self.settle(page);
        let is_walk = matches!(key, Key::Named(Named::Tab))
            && (modifiers.is_empty() || modifiers == Modifiers::SHIFT);
        if is_walk {
            self.by_keyboard = true;
            let from = self.last.filter(|_| self.left);
            return self.go(page, &scan, scan.beside(from, !modifiers.shift()));
        }
        if is_menu_key(key, modifiers) {
            self.by_keyboard = true;
            if scan.has_dialog() || scan.is_typing() {
                return Heard::Done;
            }
        }
        if let Some(direction) = direction(key).filter(|_| modifiers.is_empty()) {
            let forward = direction.x - direction.y > 0.0;
            if scan.has_menu() && direction.y != 0.0 {
                self.by_keyboard = true;
                return self.go(page, &scan, scan.beside(None, forward));
            }
            if let Some(other) = scan.other_choice(forward) {
                self.go(page, &scan, Some(other));
                return Heard::Press;
            }
        }
        let is_escape = matches!(key, Key::Named(Named::Escape));
        match (scan.is_typing(), is_escape) {
            (true, true) if scan.has_dialog() => Heard::Close,
            (true, false) => Heard::Typed,
            _ => Heard::Page,
        }
    }

    fn go<Message>(
        &mut self,
        page: &mut Page<'_, '_, Message>,
        scan: &Scan,
        wanted: Option<usize>,
    ) -> Heard {
        let scan = page.focus(scan, wanted);
        self.remember(&scan);
        Heard::Done
    }

    fn touched<Message>(&mut self, page: &mut Page<'_, '_, Message>) {
        self.by_keyboard = false;
        self.last = None;
        self.left = false;
        let scan = page.scan();
        if scan.focused().is_some_and(|target| target.is_control) {
            page.focus(&scan, None);
        }
        self.ring = None;
    }
}

enum Heard {
    Done,
    Press,
    Close,
    Typed,
    Page,
}

fn enter() -> Event {
    let key = Key::Named(Named::Enter);
    Event::Keyboard(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Enter),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

const fn is_touch(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. })
    )
}

impl<Message> Widget<Message, Theme, Renderer> for Scope<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            screen: self.screen,
            ..State::default()
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        if tree.state.downcast_ref::<State>().screen == self.screen {
            tree.diff_children(std::slice::from_ref(&self.content));
        } else {
            tree.state = self.state();
            tree.children = self.children();
        }
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        content.layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let content = self.content.as_widget_mut();
        content.operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let mut page = Page {
            content: &mut self.content,
            tree: &mut tree.children[0],
            layout,
            renderer,
        };
        let mut heard = Heard::Page;
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                heard = state.key(&mut page, key, *modifiers);
                shell.request_redraw();
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                state.settle(&mut page);
            }
            event if is_touch(event) => {
                state.touched(&mut page);
                shell.request_redraw();
            }
            _ => {}
        }
        let mut forward = |event: &Event, shell: &mut Shell<'_, Message>| {
            page.content.as_widget_mut().update(
                page.tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        };
        match heard {
            Heard::Done => shell.capture_event(),
            Heard::Press => {
                forward(&enter(), shell);
                shell.capture_event();
            }
            Heard::Close => {}
            Heard::Typed => {
                forward(event, shell);
                shell.capture_event();
            }
            Heard::Page => forward(event, shell),
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let content = self.content.as_widget();
        content.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let state = tree.state.downcast_ref::<State>();
        if let Some((bounds, clip)) = state.ring {
            let clip = clip.unwrap_or(*viewport);
            renderer::Renderer::with_layer(renderer, clip, |renderer| {
                paint_ring(renderer, bounds, style::ring(theme));
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

fn paint_ring(renderer: &mut Renderer, bounds: Rectangle, [outer, inner]: [Color; 2]) {
    let mut line = |bounds, color, width| {
        let border = Border {
            color,
            width,
            radius: ROUND.into(),
        };
        let quad = renderer::Quad {
            bounds,
            border,
            ..renderer::Quad::default()
        };
        renderer::Renderer::fill_quad(renderer, quad, Color::TRANSPARENT);
    };
    let bounds = if bounds.height < THIN {
        bounds.expand(RING)
    } else {
        bounds
    };
    line(bounds, inner, RING + 1.0);
    line(bounds, outer, RING);
}
