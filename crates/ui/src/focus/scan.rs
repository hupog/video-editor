use super::control;
use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
use iced::advanced::widget::operation::{Focusable, Operation, Scrollable};
use iced::widget::Id;
use iced::{Rectangle, Size, Vector};
use std::any::Any;
use std::ops::Range;

pub(crate) const DIALOG: Id = Id::new("focus-dialog");
pub(crate) const MENU: Id = Id::new("focus-menu");
pub(super) const CHOICES: Id = Id::new("focus-choices");

pub(super) struct Target {
    pub(super) seen: Rectangle,
    pub(super) clip: Option<Rectangle>,
    pub(super) is_control: bool,
    pub(super) is_focused: bool,
    choices: Option<usize>,
    bounds: Rectangle,
    scrolls: Vec<usize>,
}

struct Scroll {
    viewport: Rectangle,
    offset: Vector,
}

#[derive(Clone, Copy)]
enum Layer {
    Plain,
    Choices(usize),
    Dialog,
    Scroll(usize),
}

struct Dialog {
    inside: Range<usize>,
    is_menu: bool,
}

#[derive(Default)]
pub(super) struct Scan {
    targets: Vec<Target>,
    scrolls: Vec<Scroll>,
    dialog: Option<Dialog>,
    groups: usize,
    next: Option<Layer>,
    layers: Vec<Layer>,
    is_control: bool,
}

pub(super) fn shift(view: (f32, f32), target: (f32, f32)) -> f32 {
    let before = target.0 - view.0;
    let after = target.0 + target.1 - view.0 - view.1;
    if before < 0.0 {
        before
    } else {
        after.clamp(0.0, before)
    }
}

impl Scan {
    fn projected(&self, bounds: Rectangle) -> (Rectangle, Option<Rectangle>) {
        let mut seen = bounds;
        let mut clip = None;
        for scroll in self.enclosing().map(|index| &self.scrolls[index]) {
            seen = seen - scroll.offset;
            clip = match clip {
                None => Some(scroll.viewport),
                Some(inner) => Some(
                    (inner - scroll.offset)
                        .intersection(&scroll.viewport)
                        .unwrap_or(Rectangle::with_size(Size::ZERO)),
                ),
            };
        }
        (seen, clip)
    }

    fn enclosing(&self) -> impl Iterator<Item = usize> {
        self.layers.iter().rev().filter_map(|layer| match layer {
            Layer::Scroll(index) => Some(*index),
            _ => None,
        })
    }

    pub(super) const fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    pub(super) fn has_menu(&self) -> bool {
        self.dialog.as_ref().is_some_and(|dialog| dialog.is_menu)
    }

    pub(super) fn focused(&self) -> Option<&Target> {
        self.targets.iter().find(|target| target.is_focused)
    }

    pub(super) fn is_typing(&self) -> bool {
        self.focused().is_some_and(|target| !target.is_control)
    }

    pub(super) fn has_at(&self, place: Rectangle) -> bool {
        self.targets
            .iter()
            .any(|target| distance(target.seen, place) < 1.0)
    }

    pub(super) fn first(&self) -> Option<usize> {
        self.reachable().next()
    }

    fn reachable(&self) -> Range<usize> {
        let everything = 0..self.targets.len();
        self.dialog
            .as_ref()
            .map_or(everything, |dialog| dialog.inside.clone())
    }

    pub(super) fn nearest(&self, place: Rectangle, reach: f32) -> Option<usize> {
        let away = |index: &usize| distance(self.targets[*index].seen, place);
        self.reachable()
            .filter(|index| away(index) <= reach)
            .min_by(|first, second| away(first).total_cmp(&away(second)))
    }

    pub(super) fn beside(&self, left: Option<Rectangle>, forward: bool) -> Option<usize> {
        let reachable = self.reachable();
        let current = reachable
            .clone()
            .find(|index| self.targets[*index].is_focused)
            .or_else(|| self.nearest(left?, f32::INFINITY));
        neighbour(&reachable.collect::<Vec<_>>(), current, forward)
    }

    pub(super) fn other_choice(&self, forward: bool) -> Option<usize> {
        let current = self.targets.iter().position(|target| target.is_focused)?;
        let group = self.targets[current].choices?;
        let members: Vec<_> = self
            .reachable()
            .filter(|index| self.targets[*index].choices == Some(group))
            .collect();
        neighbour(&members, Some(current), forward).filter(|other| *other != current)
    }

    pub(super) fn place(&self, wanted: Option<usize>) -> Place {
        let mut offsets = Vec::new();
        if let Some(target) = wanted.map(|index| &self.targets[index]) {
            let mut bounds = target.bounds;
            for index in &target.scrolls {
                let Scroll { viewport, offset } = self.scrolls[*index];
                let moved = Vector::new(
                    shift(
                        (viewport.x + offset.x, viewport.width),
                        (bounds.x, bounds.width),
                    ),
                    shift(
                        (viewport.y + offset.y, viewport.height),
                        (bounds.y, bounds.height),
                    ),
                );
                if moved != Vector::ZERO {
                    offsets.push((*index, offset + moved));
                }
                bounds = bounds - offset - moved;
            }
        }
        Place {
            wanted,
            offsets,
            targets: 0,
            scrolls: 0,
        }
    }
}

fn distance(first: Rectangle, second: Rectangle) -> f32 {
    first.center().distance(second.center())
}

fn neighbour(members: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
    let at = current.and_then(|current| members.iter().position(|member| *member == current));
    let count = members.len();
    let next = match at {
        None if forward => 0,
        None => count.checked_sub(1)?,
        Some(at) if forward => (at + 1) % count,
        Some(at) => (at + count - 1) % count,
    };
    members.get(next).copied()
}

impl Operation for Scan {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let layer = self.next.take().unwrap_or(Layer::Plain);
        self.layers.push(layer);
        operate(self);
        if let (Some(Layer::Dialog), Some(dialog)) = (self.layers.pop(), &mut self.dialog) {
            dialog.inside.end = self.targets.len();
        }
    }

    fn container(&mut self, id: Option<&Id>, _: Rectangle) {
        self.next = None;
        let is_menu = id == Some(&MENU);
        if is_menu || id == Some(&DIALOG) {
            let first = self.targets.len();
            let inside = first..first;
            self.dialog = Some(Dialog { inside, is_menu });
            self.next = Some(Layer::Dialog);
        } else if id == Some(&CHOICES) {
            self.next = Some(Layer::Choices(self.groups));
            self.groups += 1;
        }
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        viewport: Rectangle,
        _: Rectangle,
        offset: Vector,
        _: &mut dyn Scrollable,
    ) {
        self.next = Some(Layer::Scroll(self.scrolls.len()));
        self.scrolls.push(Scroll { viewport, offset });
    }

    fn custom(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn Any) {
        self.is_control = state.is::<control::State>();
    }

    fn focusable(&mut self, _: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        let (seen, clip) = self.projected(bounds);
        let choices = self.layers.iter().rev().find_map(|layer| match layer {
            Layer::Choices(group) => Some(*group),
            _ => None,
        });
        self.targets.push(Target {
            seen,
            clip,
            is_control: std::mem::take(&mut self.is_control),
            is_focused: state.is_focused(),
            choices,
            bounds,
            scrolls: self.enclosing().collect(),
        });
    }
}

pub(super) struct Place {
    wanted: Option<usize>,
    offsets: Vec<(usize, Vector)>,
    targets: usize,
    scrolls: usize,
}

impl Operation for Place {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
        if self.wanted == Some(self.targets) {
            state.focus();
        } else if state.is_focused() {
            state.unfocus();
        }
        self.targets += 1;
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        _: Rectangle,
        _: Rectangle,
        _: Vector,
        state: &mut dyn Scrollable,
    ) {
        let found = self
            .offsets
            .iter()
            .find(|(index, _)| *index == self.scrolls);
        if let Some((_, offset)) = found {
            state.scroll_to(AbsoluteOffset {
                x: Some(offset.x),
                y: Some(offset.y),
            });
        }
        self.scrolls += 1;
    }
}

pub(super) struct Reveal {
    pub(super) id: Id,
    pub(super) top: f32,
    pub(super) height: f32,
}

impl<T> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        viewport: Rectangle,
        _: Rectangle,
        offset: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.id) {
            let moved = shift((offset.y, viewport.height), (self.top, self.height));
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(offset.y + moved),
            });
        }
    }
}
