use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};

const FAST: f32 = 10.0;

type Answer<'a, Input, Message> = Option<Box<dyn Fn(Input) -> Message + 'a>>;

pub(crate) struct Control<'a, Message> {
    content: Element<'a, Message>,
    press: Option<Message>,
    adjust: Answer<'a, Vector, Message>,
    settle: Option<Message>,
    menu: Answer<'a, Rectangle, Message>,
    menu_everywhere: bool,
    passes_keys: bool,
}

#[derive(Default)]
pub(super) struct State {
    is_focused: bool,
    is_adjusting: bool,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.is_focused
    }

    fn focus(&mut self) {
        self.is_focused = true;
    }

    fn unfocus(&mut self) {
        self.is_focused = false;
    }
}

pub(crate) fn control<'a, Message>(
    content: impl Into<Element<'a, Message>>,
) -> Control<'a, Message> {
    Control {
        content: content.into(),
        press: None,
        adjust: None,
        settle: None,
        menu: None,
        menu_everywhere: false,
        passes_keys: false,
    }
}

pub(super) fn is_menu_key(key: &Key, modifiers: Modifiers) -> bool {
    match key {
        Key::Named(Named::ContextMenu) => true,
        Key::Named(Named::F10) => modifiers == Modifiers::SHIFT,
        _ => false,
    }
}

fn is_press_key(key: &Key, modifiers: Modifiers) -> bool {
    modifiers.is_empty() && matches!(key, Key::Named(Named::Enter | Named::Space))
}

pub(super) const fn direction(key: &Key) -> Option<Vector> {
    match key {
        Key::Named(Named::ArrowLeft) => Some(Vector::new(-1.0, 0.0)),
        Key::Named(Named::ArrowRight) => Some(Vector::new(1.0, 0.0)),
        Key::Named(Named::ArrowUp) => Some(Vector::new(0.0, 1.0)),
        Key::Named(Named::ArrowDown) => Some(Vector::new(0.0, -1.0)),
        _ => None,
    }
}

fn amount(key: &Key, modifiers: Modifiers) -> Option<Vector> {
    let direction = direction(key)?;
    match modifiers {
        Modifiers::SHIFT => Some(direction * FAST),
        _ => modifiers.is_empty().then_some(direction),
    }
}

impl<'a, Message: Clone> Control<'a, Message> {
    pub(crate) fn press(mut self, message: Option<Message>) -> Self {
        self.press = message;
        self
    }

    pub(crate) fn adjust(
        mut self,
        change: impl Fn(Vector) -> Message + 'a,
        settle: Option<Message>,
    ) -> Self {
        self.adjust = Some(Box::new(change));
        self.settle = settle;
        self
    }

    pub(crate) fn menu(mut self, open: impl Fn(Rectangle) -> Message + 'a) -> Self {
        self.menu = Some(Box::new(open));
        self
    }

    pub(crate) const fn menu_everywhere(mut self) -> Self {
        self.menu_everywhere = true;
        self
    }

    pub(crate) const fn passes_keys(mut self, passes: bool) -> Self {
        self.passes_keys = passes;
        self
    }

    const fn is_enabled(&self) -> bool {
        self.press.is_some() || self.adjust.is_some() || self.menu.is_some()
    }

    fn hear(&self, state: &mut State, event: &keyboard::Event, shell: &mut Shell<'_, Message>) {
        match event {
            keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            } if state.is_focused && !self.passes_keys => {
                if is_press_key(key, *modifiers) && (self.press.is_some() || !self.is_enabled()) {
                    if let Some(message) = self.press.clone().filter(|_| !repeat) {
                        shell.publish(message);
                    }
                    shell.capture_event();
                } else if let (Some(adjust), Some(by)) = (&self.adjust, amount(key, *modifiers)) {
                    state.is_adjusting = true;
                    shell.publish(adjust(by));
                    shell.capture_event();
                }
            }
            keyboard::Event::KeyReleased { key, .. }
                if state.is_adjusting && direction(key).is_some() =>
            {
                state.is_adjusting = false;
                if let Some(message) = self.settle.clone() {
                    shell.publish(message);
                }
            }
            _ => {}
        }
    }

    fn opened(&self, state: &State, event: &Event, bounds: Rectangle) -> Option<Message> {
        let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
            return None;
        };
        let open = self.menu.as_ref()?;
        let heard = state.is_focused || self.menu_everywhere;
        (heard && is_menu_key(key, *modifiers)).then(|| open(bounds))
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Control<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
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
        let state = tree.state.downcast_mut::<State>();
        if self.is_enabled() || state.is_focused {
            operation.custom(None, layout.bounds(), state);
            operation.focusable(None, layout.bounds(), state);
        }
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
        if let Event::Keyboard(event) = event {
            self.hear(state, event, shell);
        }
        if shell.is_event_captured() {
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        if let Some(message) = self.opened(state, event, layout.bounds()) {
            shell.publish(message);
            shell.capture_event();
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

impl<'a, Message: Clone + 'a> From<Control<'a, Message>> for Element<'a, Message> {
    fn from(control: Control<'a, Message>) -> Self {
        Self::new(control)
    }
}
