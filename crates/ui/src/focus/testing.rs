use iced::advanced::widget::operation::{Focusable, Operation, TextInput};
use iced::event::Status;
use iced::keyboard::key::{NativeCode, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};
use iced::widget::Id;
use iced::{Element, Event, Font, Pixels, Rectangle, Renderer, Size, Theme, mouse, window};
use iced_test::core::clipboard;
use iced_test::core::renderer::{Headless, Style};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use std::time::Instant;

#[derive(Default)]
pub(crate) struct Seen {
    texts: Vec<(Rectangle, String)>,
    focused: Option<Rectangle>,
    texts_before: usize,
    next_is_field: bool,
    pub(crate) in_field: bool,
    pub(crate) reachable: usize,
}

impl Seen {
    pub(crate) fn focused(&self) -> Option<Rectangle> {
        self.focused
    }

    pub(crate) fn label(&self) -> String {
        let inside = |bounds: &Rectangle| {
            self.focused
                .is_some_and(|focused| focused.contains(bounds.center()))
        };
        let found = self.texts[self.texts_before..]
            .iter()
            .filter(|(bounds, text)| inside(bounds) && !text.is_empty());
        found
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(crate) fn times(&self, wanted: &str) -> usize {
        let found = self.texts.iter().filter(|(_, text)| text.contains(wanted));
        found.count()
    }

    pub(crate) fn shows(&self, wanted: &str) -> bool {
        self.texts.iter().any(|(_, text)| text.contains(wanted))
    }
}

impl Operation for Seen {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
        self.texts.push((bounds, text.to_owned()));
    }

    fn text_input(&mut self, _: Option<&Id>, _: Rectangle, _: &mut dyn TextInput) {
        self.next_is_field = true;
    }

    fn focusable(&mut self, _: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        self.reachable += 1;
        let is_field = std::mem::take(&mut self.next_is_field);
        if state.is_focused() {
            assert!(self.focused.is_none(), "only one thing has the focus");
            self.focused = Some(bounds);
            self.texts_before = self.texts.len();
            self.in_field = is_field;
        }
    }
}

pub(crate) struct Screen {
    cache: Option<Cache>,
    renderer: Renderer,
    size: Size,
    pub(crate) cursor: mouse::Cursor,
}

pub(crate) fn pressed(key: Key, modifiers: Modifiers) -> Event {
    let text = match &key {
        Key::Character(text) => Some(text.clone()),
        Key::Named(keyboard::key::Named::Space) => Some(" ".into()),
        _ => None,
    };
    Event::Keyboard(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: Physical::Unidentified(NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        text: text.filter(|_| !modifiers.command() && !modifiers.alt()),
        repeat: false,
    })
}

pub(crate) fn released(key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyReleased {
        modified_key: key.clone(),
        key,
        physical_key: Physical::Unidentified(NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
    })
}

impl Screen {
    pub(crate) fn new(size: Size) -> Self {
        let renderer = <Renderer as Headless>::new(Font::default(), Pixels(16.0), None);
        let renderer = iced_test::futures::futures::executor::block_on(renderer);
        Self {
            cache: Some(Cache::default()),
            renderer: renderer.expect("the tests draw without a window"),
            size,
            cursor: mouse::Cursor::Unavailable,
        }
    }

    pub(crate) fn send<Message>(
        &mut self,
        view: Element<'_, Message>,
        events: &[Event],
    ) -> (Vec<Message>, Vec<Status>) {
        let mut messages = Vec::new();
        let cache = self.cache.take().unwrap_or_default();
        let mut shown = UserInterface::build(view, self.size, cache, &mut self.renderer);
        let redraw = Event::Window(window::Event::RedrawRequested(Instant::now()));
        let mut statuses = Vec::new();
        for events in [&[redraw], events] {
            let (_, heard) = shown.update(
                events,
                self.cursor,
                &mut self.renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            statuses = heard;
        }
        self.cache = Some(shown.into_cache());
        (messages, statuses)
    }

    pub(crate) fn draw<Message>(&mut self, view: Element<'_, Message>) -> (Instant, Vec<u8>) {
        let cache = self.cache.take().unwrap_or_default();
        let mut shown = UserInterface::build(view, self.size, cache, &mut self.renderer);
        let redraw = Event::Window(window::Event::RedrawRequested(Instant::now()));
        shown.update(
            &[redraw],
            self.cursor,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        let theme = Theme::Dark;
        let style = iced::theme::Base::base(&theme);
        let style = Style {
            text_color: style.text_color,
        };
        shown.draw(&mut self.renderer, &theme, &style, self.cursor);
        self.cache = Some(shown.into_cache());
        let ready = Instant::now();
        let size = Size::new(1500, 920);
        let color = iced::Color::BLACK;
        let picture = Headless::screenshot(&mut self.renderer, size, 1.0, color);
        (ready, picture)
    }

    pub(crate) fn operate<Message>(
        &mut self,
        view: Element<'_, Message>,
        operation: &mut dyn Operation,
    ) {
        let cache = self.cache.take().unwrap_or_default();
        let mut shown = UserInterface::build(view, self.size, cache, &mut self.renderer);
        shown.operate(&self.renderer, operation);
        self.cache = Some(shown.into_cache());
    }

    pub(crate) fn picture<Message>(
        &mut self,
        view: Element<'_, Message>,
        theme: &Theme,
        pixels: Size<u32>,
    ) -> Vec<u8> {
        let cache = self.cache.take().unwrap_or_default();
        let mut shown = UserInterface::build(view, self.size, cache, &mut self.renderer);
        let style = Style {
            text_color: theme.palette().text,
        };
        let redraw = Event::Window(window::Event::RedrawRequested(Instant::now()));
        shown.update(
            &[redraw],
            self.cursor,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        shown.draw(&mut self.renderer, theme, &style, self.cursor);
        self.cache = Some(shown.into_cache());
        let background = theme.palette().background;
        Headless::screenshot(&mut self.renderer, pixels, 1.0, background)
    }

    pub(crate) fn look<Message>(&mut self, view: Element<'_, Message>) -> Seen {
        let mut seen = Seen::default();
        self.operate(view, &mut seen);
        seen
    }
}
