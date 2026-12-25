use super::testing::{Screen, Seen, pressed, released};
use super::widgets::Button;
use super::*;
use iced::event::Status;
use iced::widget::{Column, column, scrollable, space, stack, text, text_editor, text_input};
use iced::{Fill, Point};

const TAB: Key = Key::Named(Named::Tab);
const ENTER: Key = Key::Named(Named::Enter);
const SPACE: Key = Key::Named(Named::Space);
const DOWN: Key = Key::Named(Named::ArrowDown);
const NONE: Modifiers = Modifiers::empty();

#[derive(Clone, Debug, PartialEq)]
enum Said {
    Pressed(&'static str),
    Slid(f64),
    Released,
    Typed(String),
    Asked,
}

#[derive(Default)]
struct Page {
    menu: bool,
    dialog: bool,
    without: Option<&'static str>,
    value: f64,
    screen: Option<&'static str>,
}

fn named<'a>(name: &'static str) -> Button<'a, Said> {
    button(text(name)).on_press(Said::Pressed(name))
}

impl Page {
    fn view(&self) -> Element<'_, Said> {
        let mut page = Column::new();
        for name in ["one", "two"] {
            if self.without != Some(name) {
                page = page.push(named(name));
            }
        }
        page = page
            .push(button(text("off")).on_press_maybe(None))
            .push(text_input("", "").on_input(Said::Typed))
            .push(
                slider(0.0..=10.0, self.value, Said::Slid)
                    .step(0.5)
                    .on_release(Said::Released),
            )
            .push(choices(column![named("left"), named("right")]))
            .push(control(text("area")).menu(|_| Said::Asked));
        let mut layers = stack![page];
        if self.menu {
            let menu = column![named("cut"), named("paste")];
            layers = layers.push(container(menu).id(MENU));
        }
        if self.dialog {
            let dialog = column![text_input("", "").on_input(Said::Typed), named("done")];
            layers = layers.push(container(dialog).id(DIALOG));
        }
        scope(self.screen.unwrap_or("page"), layers)
    }
}

struct User {
    page: Page,
    screen: Screen,
}

impl User {
    fn new() -> Self {
        Self {
            page: Page::default(),
            screen: Screen::new(Size::new(400.0, 600.0)),
        }
    }

    fn send(&mut self, event: Event) -> (Vec<Said>, Status) {
        let (said, statuses) = self.screen.send(self.page.view(), &[event]);
        (said, statuses[0])
    }

    fn press(&mut self, key: Key) -> Vec<Said> {
        self.send(pressed(key, NONE)).0
    }

    fn back(&mut self) {
        self.send(pressed(TAB, Modifiers::SHIFT));
    }

    fn click(&mut self, at: Point) -> Vec<Said> {
        self.screen.cursor = mouse::Cursor::Available(at);
        let press = mouse::Event::ButtonPressed(mouse::Button::Left);
        let release = mouse::Event::ButtonReleased(mouse::Button::Left);
        let events = [press, release].map(Event::Mouse);
        self.screen.send(self.page.view(), &events).0
    }

    fn settle(&mut self) -> Seen {
        self.screen.send(self.page.view(), &[]);
        self.screen.look(self.page.view())
    }

    fn on(&mut self) -> String {
        self.settle().label()
    }

    fn tab_to(&mut self, label: &str) {
        for _ in 0..20 {
            self.press(TAB);
            if self.on() == label {
                return;
            }
        }
        panic!("{label} is not reachable");
    }
}

#[test]
fn tab_walks_in_reading_order_and_comes_back() {
    let mut user = User::new();
    let mut walked = Vec::new();
    for _ in 0..8 {
        user.press(TAB);
        walked.push(user.on());
    }
    let order = ["one", "two", "", "", "left", "right", "area", "one"];
    assert_eq!(walked, order);
    user.back();
    assert_eq!(user.on(), "area");
}

#[test]
fn enter_and_space_press_the_focused_button_only() {
    let mut user = User::new();
    assert_eq!(user.send(pressed(SPACE, NONE)), (vec![], Status::Ignored));
    user.tab_to("two");
    for key in [ENTER, SPACE] {
        let answer = user.send(pressed(key, NONE));
        assert_eq!(answer, (vec![Said::Pressed("two")], Status::Captured));
    }
    let held = pressed(SPACE, NONE);
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        physical_key,
        location,
        modifiers,
        text,
        ..
    }) = held
    else {
        panic!("a key was pressed");
    };
    let held = Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        physical_key,
        location,
        modifiers,
        text,
        repeat: true,
    });
    assert_eq!(user.send(held), (vec![], Status::Captured));
    let other = pressed(Key::Character("k".into()), NONE);
    assert_eq!(user.send(other).1, Status::Ignored);
}

#[test]
fn a_mouse_click_leaves_space_to_the_player() {
    let mut user = User::new();
    user.tab_to("two");
    let at = Point::new(10.0, 10.0);
    assert_eq!(user.click(at), [Said::Pressed("one")]);
    assert_eq!(user.settle().focused(), None);
    assert_eq!(user.send(pressed(SPACE, NONE)), (vec![], Status::Ignored));
}

#[test]
fn a_focused_button_that_turns_off_keeps_its_place() {
    let mut off = false;
    let mut screen = Screen::new(Size::new(200.0, 200.0));
    let view = |off: bool| {
        let first = button(text("first")).on_press_maybe((!off).then_some(Said::Pressed("first")));
        scope("page", column![first, named("second")])
    };
    screen.send(view(off), &[pressed(TAB, NONE)]);
    off = true;
    let (said, statuses) = screen.send(view(off), &[pressed(SPACE, NONE)]);
    assert_eq!((said, statuses), (vec![], vec![Status::Captured]));
    screen.send(view(off), &[pressed(TAB, NONE)]);
    assert_eq!(screen.look(view(off)).label(), "second");
}

#[test]
fn holding_an_arrow_slides_and_settles_once() {
    let mut user = User::new();
    user.page.value = 2.0;
    user.tab_to("two");
    user.press(TAB);
    user.press(TAB);
    let up = Key::Named(Named::ArrowUp);
    assert_eq!(user.press(up.clone()), [Said::Slid(2.5)]);
    user.page.value = 2.5;
    let fast = pressed(Key::Named(Named::ArrowLeft), Modifiers::SHIFT);
    assert_eq!(user.send(fast).0, [Said::Slid(0.0)]);
    assert_eq!(user.send(released(up.clone(), NONE)).0, [Said::Released]);
    assert_eq!(user.send(released(up, NONE)).0, []);
    assert_eq!(user.send(pressed(SPACE, NONE)).1, Status::Ignored);
}

#[test]
fn arrows_change_the_choice() {
    let mut user = User::new();
    user.tab_to("left");
    let right = Key::Named(Named::ArrowRight);
    assert_eq!(user.press(right.clone()), [Said::Pressed("right")]);
    assert_eq!(user.on(), "right");
    assert_eq!(user.press(right), [Said::Pressed("left")]);
    user.tab_to("one");
    assert_eq!(user.send(pressed(DOWN, NONE)).1, Status::Ignored);
}

#[test]
fn a_menu_keeps_the_focus_and_gives_it_back() {
    let mut user = User::new();
    user.tab_to("area");
    let menu_key = pressed(Key::Named(Named::F10), Modifiers::SHIFT);
    assert_eq!(user.send(menu_key), (vec![Said::Asked], Status::Captured));
    user.page.menu = true;
    assert_eq!(user.on(), "cut");
    user.press(DOWN);
    assert_eq!(user.on(), "paste");
    user.press(TAB);
    assert_eq!(user.on(), "cut");
    user.back();
    assert_eq!(user.press(ENTER), [Said::Pressed("paste")]);
    user.page.menu = false;
    assert_eq!(user.on(), "area");
}

#[test]
fn a_menu_opened_with_the_mouse_does_not_take_the_keyboard() {
    let mut user = User::new();
    user.click(Point::new(10.0, 10.0));
    user.page.menu = true;
    assert_eq!(user.settle().focused(), None);
    user.press(DOWN);
    assert_eq!(user.on(), "cut");
}

#[test]
fn escape_reaches_a_dialog_even_while_typing_in_it() {
    let mut user = User::new();
    user.tab_to("one");
    user.page.dialog = true;
    assert!(user.settle().in_field);
    let escape = pressed(Key::Named(Named::Escape), NONE);
    assert_eq!(user.send(escape).1, Status::Ignored);
    user.page.dialog = false;
    assert_eq!(user.on(), "one");
}

#[test]
fn keys_never_leave_a_text_field() {
    let mut user = User::new();
    user.tab_to("two");
    user.press(TAB);
    assert!(user.settle().in_field);
    let letter = |letter: &str| Key::Character(letter.into());
    assert_eq!(user.press(letter("k")), [Said::Typed("k".into())]);
    for (key, modifiers) in [
        (SPACE, NONE),
        (ENTER, NONE),
        (DOWN, NONE),
        (letter("k"), Modifiers::COMMAND),
        (letter("z"), Modifiers::COMMAND),
        (Key::Named(Named::ArrowLeft), Modifiers::ALT),
        (Key::Named(Named::ContextMenu), NONE),
    ] {
        let status = user.send(pressed(key.clone(), modifiers)).1;
        assert_eq!(status, Status::Captured, "{key:?}");
    }
    user.press(Key::Named(Named::Escape));
    assert_eq!(user.settle().focused(), None);
    user.back();
    assert_eq!(user.on(), "two");
}

#[test]
fn tab_leaves_a_text_editor() {
    let content = text_editor::Content::with_text("words");
    let mut screen = Screen::new(Size::new(300.0, 300.0));
    let view = || -> Element<'_, Said> {
        let editor = text_editor(&content).on_action(|_| Said::Asked);
        scope("page", column![editor, named("after")])
    };
    screen.send(view(), &[pressed(TAB, NONE)]);
    let (_, statuses) = screen.send(view(), &[pressed(DOWN, NONE)]);
    assert_eq!(statuses, [Status::Captured]);
    let (said, _) = screen.send(view(), &[pressed(TAB, NONE)]);
    assert_eq!(said, []);
    assert_eq!(screen.look(view()).label(), "after");
}

#[test]
fn focus_moves_to_the_nearest_thing_when_its_place_disappears() {
    let mut user = User::new();
    user.tab_to("two");
    user.page.without = Some("two");
    assert!(user.settle().focused().is_some());
    user.tab_to("one");
    user.page.screen = Some("other");
    assert_eq!(user.settle().focused(), None);
}

#[test]
fn what_gets_the_focus_is_scrolled_into_view() {
    let names: Vec<_> = (0..40).map(|index| format!("item {index}")).collect();
    let mut screen = Screen::new(Size::new(200.0, 200.0));
    let view = || {
        let list = names.iter().fold(Column::new(), |list, name| {
            list.push(button(text(name)).on_press(Said::Asked))
        });
        let list = scrollable(list).height(Fill);
        scope("page", column![space().height(50), list])
    };
    for modifiers in [Modifiers::SHIFT, NONE] {
        screen.send(view(), &[pressed(TAB, modifiers)]);
        let mut scan = Scan::default();
        screen.operate(view(), &mut scan);
        let target = scan.focused().unwrap();
        let clip = target.clip.unwrap();
        assert!(target.seen.is_within(&clip), "{:?}", target.seen);
    }
}

#[test]
fn the_ring_is_drawn_around_the_focus() {
    for theme in [contracts::ThemeDto::Dark, contracts::ThemeDto::Light] {
        let theme = style::theme(theme);
        let page = Page::default();
        let mut screen = iced_test::simulator(page.view());
        let folder = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        let before = screen.snapshot(&theme).unwrap();
        assert!(before.matches_hash(folder.join("page")).unwrap());
        screen.simulate([pressed(TAB, NONE)]);
        let ringed = screen.snapshot(&theme).unwrap();
        let is_same = ringed.matches_hash(folder.join("page")).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        assert!(!is_same);
    }
}
