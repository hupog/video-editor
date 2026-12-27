use super::control::control;
use iced::widget;
use iced::widget::button::{Status, Style};
use iced::{Element, Length, Padding, Theme, Vector};
use std::ops::RangeInclusive;
use std::rc::Rc;

pub(crate) struct Button<'a, Message> {
    inner: widget::Button<'a, Message>,
    press: Option<Message>,
    passes_keys: bool,
}

pub(crate) fn button<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Button<'a, Message> {
    Button {
        inner: widget::button(content),
        press: None,
        passes_keys: false,
    }
}

impl<'a, Message: Clone + 'a> Button<'a, Message> {
    fn with(
        self,
        change: impl FnOnce(widget::Button<'a, Message>) -> widget::Button<'a, Message>,
    ) -> Self {
        Self {
            inner: change(self.inner),
            ..self
        }
    }

    pub(crate) fn width(self, width: impl Into<Length>) -> Self {
        self.with(|button| button.width(width))
    }

    pub(crate) fn height(self, height: impl Into<Length>) -> Self {
        self.with(|button| button.height(height))
    }

    pub(crate) fn padding(self, padding: impl Into<Padding>) -> Self {
        self.with(|button| button.padding(padding))
    }

    pub(crate) fn style(self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.with(|button| button.style(style))
    }

    pub(crate) fn on_press(self, message: Message) -> Self {
        self.on_press_maybe(Some(message))
    }

    pub(crate) fn on_press_maybe(self, message: Option<Message>) -> Self {
        Self {
            press: message.clone(),
            ..self.with(|button| button.on_press_maybe(message))
        }
    }

    pub(crate) fn passes_keys(self, passes_keys: bool) -> Self {
        Self {
            passes_keys,
            ..self
        }
    }
}

impl<'a, Message: Clone + 'a> From<Button<'a, Message>> for Element<'a, Message> {
    fn from(button: Button<'a, Message>) -> Self {
        control(button.inner)
            .press(button.press)
            .passes_keys(button.passes_keys)
            .into()
    }
}

pub(crate) trait Amount: Copy + Into<f64> + 'static {
    fn of(value: f64) -> Self;
}

impl Amount for f64 {
    fn of(value: f64) -> Self {
        value
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "sliders need no more than f32 precision"
)]
impl Amount for f32 {
    fn of(value: f64) -> Self {
        value as Self
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value stays inside the range of the slider"
)]
impl Amount for u32 {
    fn of(value: f64) -> Self {
        value.round() as Self
    }
}

pub(crate) struct Slider<'a, Message> {
    range: RangeInclusive<f64>,
    value: f64,
    step: f64,
    width: Length,
    change: Rc<dyn Fn(f64) -> Message + 'a>,
    release: Option<Message>,
}

pub(crate) fn slider<'a, T: Amount, Message: Clone + 'a>(
    range: RangeInclusive<T>,
    value: T,
    change: impl Fn(T) -> Message + 'a,
) -> Slider<'a, Message> {
    Slider {
        range: (*range.start()).into()..=(*range.end()).into(),
        value: value.into(),
        step: 1.0,
        width: Length::Fill,
        change: Rc::new(move |value| change(T::of(value))),
        release: None,
    }
}

impl<Message> Slider<'_, Message> {
    pub(crate) fn step(self, step: impl Into<f64>) -> Self {
        Self {
            step: step.into(),
            ..self
        }
    }

    pub(crate) fn width(self, width: impl Into<Length>) -> Self {
        Self {
            width: width.into(),
            ..self
        }
    }

    pub(crate) fn on_release(self, message: Message) -> Self {
        Self {
            release: Some(message),
            ..self
        }
    }
}

fn stepped(range: &RangeInclusive<f64>, value: f64, step: f64, by: Vector) -> f64 {
    let (start, end) = (*range.start(), *range.end());
    let count = (value - start) / step + f64::from(by.x + by.y);
    (start + count.round() * step).clamp(start, end)
}

impl<'a, Message: Clone + 'a> From<Slider<'a, Message>> for Element<'a, Message> {
    fn from(slider: Slider<'a, Message>) -> Self {
        let Slider {
            range,
            value,
            step,
            width,
            change,
            release,
        } = slider;
        let moved = Rc::clone(&change);
        let mut inner = widget::slider(range.clone(), value, move |value| moved(value))
            .step(step)
            .width(width);
        if let Some(message) = release.clone() {
            inner = inner.on_release(message);
        }
        control(inner)
            .adjust(move |by| change(stepped(&range, value, step, by)), release)
            .into()
    }
}
