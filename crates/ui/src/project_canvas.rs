use crate::focus::{self, button};
use crate::style;
use crate::texts::Language;
use contracts::{FrameRateDto, TimelineCommandDto, TimelineDto};
use iced::widget::{Row, column, container, row, text, text_input};
use iced::{Center, Element, Fill};

const SHAPES: [(&str, (u32, u32)); 7] = [
    ("16:9", (1920, 1080)),
    ("9:16", (1080, 1920)),
    ("1:1", (1080, 1080)),
    ("4:5", (1080, 1350)),
    ("4:3", (1440, 1080)),
    ("1.85:1", (1998, 1080)),
    ("2.39:1", (2048, 858)),
];
const LARGEST: u32 = 8192;
const SMALLEST: u32 = 128;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Shaped((u32, u32)),
    WidthTyped(String),
    HeightTyped(String),
    Rated(FrameRateDto),
    Applied,
    Closed,
}

pub(crate) struct ProjectCanvas {
    width: String,
    height: String,
    rate: Option<FrameRateDto>,
}

impl ProjectCanvas {
    pub(crate) fn of(timeline: &TimelineDto) -> Self {
        Self {
            width: timeline.width.to_string(),
            height: timeline.height.to_string(),
            rate: FrameRateDto::of_frame(timeline.frame_ticks),
        }
    }

    pub(crate) fn update(&mut self, message: Message) {
        match message {
            Message::Shaped((width, height)) => {
                self.width = width.to_string();
                self.height = height.to_string();
            }
            Message::WidthTyped(typed) => self.width = typed,
            Message::HeightTyped(typed) => self.height = typed,
            Message::Rated(rate) => self.rate = Some(rate),
            Message::Applied | Message::Closed => {}
        }
    }

    fn size(&self) -> Option<(u32, u32)> {
        let side = |typed: &str| {
            let side = typed.trim().parse().ok();
            side.filter(|side: &u32| (SMALLEST..=LARGEST).contains(side) && side.is_multiple_of(2))
        };
        Some((side(&self.width)?, side(&self.height)?))
    }

    pub(crate) fn command(&self) -> Option<TimelineCommandDto> {
        let (width, height) = self.size()?;
        Some(TimelineCommandDto::SetCanvas {
            width,
            height,
            frame_rate: self.rate,
        })
    }

    pub(crate) fn view<'a>(&self, language: Language) -> Element<'a, Message> {
        let chip = |label, active, message| {
            Element::from(
                button(text(label).size(12))
                    .padding([4, 10])
                    .style(style::toggle(active))
                    .on_press(message),
            )
        };
        let size = self.size();
        let shapes = SHAPES
            .into_iter()
            .map(|(name, shape)| chip(name, size == Some(shape), Message::Shaped(shape)));
        let rates = FrameRateDto::ALL
            .into_iter()
            .map(|rate| chip(rate.name(), self.rate == Some(rate), Message::Rated(rate)));
        let typed = |hint, value: &str, message: fn(String) -> Message| {
            text_input(hint, value).on_input(message).size(12).width(80)
        };
        let wrapped = |chips: Vec<Element<'a, Message>>| {
            Row::with_children(chips)
                .spacing(6)
                .align_y(Center)
                .wrap()
                .vertical_spacing(6)
        };
        let wrong = size.is_none().then(|| {
            let range = language.pick(
                "Escribe dos números pares entre 128 y 8192.",
                "Write two even numbers between 128 and 8192.",
            );
            text(range).size(12).style(text::warning)
        });
        let sizes = row![
            text(language.pick("Lienzo", "Canvas")).size(12).width(150),
            wrapped(shapes.collect()),
            typed(
                language.pick("ancho", "width"),
                &self.width,
                Message::WidthTyped
            ),
            text("×").size(12),
            typed(
                language.pick("alto", "height"),
                &self.height,
                Message::HeightTyped
            ),
            wrong,
        ];
        let pace = language.pick("Fotogramas por segundo", "Frames per second");
        let rates = row![
            text(pace).size(12).width(150),
            container(wrapped(rates.collect())).width(Fill),
            button(text(language.pick("Aplicar", "Apply")).size(12))
                .style(style::chosen)
                .on_press_maybe(size.map(|_| Message::Applied)),
            button(text("✕").size(12))
                .style(style::quiet)
                .on_press(Message::Closed),
        ];
        let rows = [sizes, rates].map(|row| row.spacing(8).align_y(Center).into());
        container(column(rows).spacing(8))
            .id(focus::DIALOG)
            .padding([6, 10])
            .style(style::notice)
            .into()
    }
}
