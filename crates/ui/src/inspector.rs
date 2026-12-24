use crate::editor::Message;
use crate::style;
use crate::texts::Language;
use contracts::{
    ClipDto, ClipKind, ColorDto, LookDto, TICKS_PER_SECOND, TimelineCommandDto, TrackType,
    TransitionDto, TransitionStyle, VolumeDto,
};
use iced::widget::{Column, button, column, row, scrollable, slider, text, text_input};
use iced::{Center, Element, Fill};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Property {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
    Speed,
    Gain,
    FadeIn,
    FadeOut,
    Exposure,
    Contrast,
    Saturation,
    Temperature,
}

#[derive(Clone, Debug)]
pub(crate) struct Inspected {
    pub(crate) clip: Uuid,
    track: TrackType,
    is_media: bool,
    pub(crate) text: Option<String>,
    look: LookDto,
    color: ColorDto,
    volume: VolumeDto,
    speed: f32,
    transition: Option<TransitionDto>,
}

fn seconds(ticks: i64) -> f32 {
    crate::timeline::seconds(ticks)
}

impl Inspected {
    pub(crate) fn new(track: TrackType, clip: &ClipDto) -> Self {
        Self {
            clip: clip.id,
            track,
            is_media: matches!(clip.kind, ClipKind::Asset { .. }),
            text: match &clip.kind {
                ClipKind::Asset { .. } => None,
                ClipKind::Title { text } | ClipKind::Caption { text } => Some(text.clone()),
            },
            look: clip.look,
            color: clip.color,
            volume: clip.volume,
            speed: clip.speed_percent,
            transition: clip.transition,
        }
    }

    pub(crate) fn set(&mut self, property: Property, value: f32) {
        match property {
            Property::X => self.look.x = value / 100.0,
            Property::Y => self.look.y = value / 100.0,
            Property::Scale => self.look.scale = value / 100.0,
            Property::Rotation => self.look.rotation_degrees = value,
            Property::Opacity => self.look.opacity = value / 100.0,
            Property::Speed => self.speed = value,
            Property::Gain => self.volume.gain_db = value,
            Property::FadeIn => self.volume.fade_in_ticks = crate::timeline::ticks(value),
            Property::FadeOut => self.volume.fade_out_ticks = crate::timeline::ticks(value),
            Property::Exposure => self.color.exposure = value,
            Property::Contrast => self.color.contrast = value / 100.0,
            Property::Saturation => self.color.saturation = value / 100.0,
            Property::Temperature => self.color.temperature = value / 100.0,
        }
    }

    pub(crate) fn command(&self, property: Property) -> TimelineCommandDto {
        let clip = self.clip;
        match property {
            Property::X
            | Property::Y
            | Property::Scale
            | Property::Rotation
            | Property::Opacity => TimelineCommandDto::SetLook {
                clip,
                look: self.look,
            },
            Property::Speed => TimelineCommandDto::SetSpeed {
                clip,
                percent: self.speed,
            },
            Property::Gain | Property::FadeIn | Property::FadeOut => {
                TimelineCommandDto::SetVolume {
                    clip,
                    volume: self.volume,
                }
            }
            Property::Exposure
            | Property::Contrast
            | Property::Saturation
            | Property::Temperature => TimelineCommandDto::SetColor {
                clip,
                color: self.color,
            },
        }
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        let mut content = Column::new().spacing(8).padding(12);
        if let Some(value) = &self.text {
            content = content.push(heading(language.pick("Texto", "Text"))).push(
                text_input("", value)
                    .on_input(Message::TextTyped)
                    .on_submit(Message::TextAccepted)
                    .size(14),
            );
        }
        let sound = self.is_media && self.track == TrackType::Audio;
        if self.track == TrackType::Video {
            content = content.push(self.look(language));
        }
        if sound {
            content = content.push(self.sound(language));
        }
        if self.is_media {
            content = content
                .push(heading(language.pick("Velocidad", "Speed")))
                .push(control("%", Property::Speed, 10.0..=400.0, self.speed, 1.0));
        }
        if self.is_media && self.track == TrackType::Video {
            content = content.push(self.color(language));
        }
        if self.track == TrackType::Video {
            content = content.push(self.transition(language));
        }
        scrollable(content).height(Fill).into()
    }

    fn look(&self, language: Language) -> Element<'_, Message> {
        let look = &self.look;
        column![
            heading(language.pick("Imagen", "Picture")),
            control("X", Property::X, -100.0..=100.0, look.x * 100.0, 0.5),
            control("Y", Property::Y, -100.0..=100.0, look.y * 100.0, 0.5),
            control(
                language.pick("Escala", "Scale"),
                Property::Scale,
                10.0..=400.0,
                look.scale * 100.0,
                1.0
            ),
            control(
                language.pick("Rotación", "Rotation"),
                Property::Rotation,
                -180.0..=180.0,
                look.rotation_degrees,
                1.0
            ),
            control(
                language.pick("Opacidad", "Opacity"),
                Property::Opacity,
                0.0..=100.0,
                look.opacity * 100.0,
                1.0
            ),
        ]
        .spacing(6)
        .into()
    }

    fn sound(&self, language: Language) -> Element<'_, Message> {
        let volume = &self.volume;
        column![
            heading(language.pick("Sonido", "Sound")),
            control("dB", Property::Gain, -40.0..=12.0, volume.gain_db, 0.5),
            control(
                language.pick("Entrada", "Fade in"),
                Property::FadeIn,
                0.0..=5.0,
                seconds(volume.fade_in_ticks),
                0.1
            ),
            control(
                language.pick("Salida", "Fade out"),
                Property::FadeOut,
                0.0..=5.0,
                seconds(volume.fade_out_ticks),
                0.1
            ),
        ]
        .spacing(6)
        .into()
    }

    fn color(&self, language: Language) -> Element<'_, Message> {
        let color = &self.color;
        column![
            heading(language.pick("Color", "Color")),
            control(
                language.pick("Exposición", "Exposure"),
                Property::Exposure,
                -3.0..=3.0,
                color.exposure,
                0.05
            ),
            control(
                language.pick("Contraste", "Contrast"),
                Property::Contrast,
                0.0..=200.0,
                color.contrast * 100.0,
                1.0
            ),
            control(
                language.pick("Saturación", "Saturation"),
                Property::Saturation,
                0.0..=200.0,
                color.saturation * 100.0,
                1.0
            ),
            control(
                language.pick("Temperatura", "Temperature"),
                Property::Temperature,
                -50.0..=50.0,
                color.temperature * 100.0,
                1.0
            ),
        ]
        .spacing(6)
        .into()
    }

    fn transition(&self, language: Language) -> Element<'_, Message> {
        let current = self.transition.map(|transition| transition.style);
        let choice = |label, style: Option<TransitionStyle>| {
            let transition = style.map(|style| TransitionDto {
                style,
                duration_ticks: TICKS_PER_SECOND / 2,
            });
            button(text(label).size(12))
                .padding([4, 8])
                .style(style::toggle(current == style))
                .on_press(Message::Edit(TimelineCommandDto::SetTransition {
                    clip: self.clip,
                    transition,
                }))
        };
        column![
            heading(language.pick("Transición de entrada", "Transition in")),
            row![
                choice(language.pick("Corte", "Cut"), None),
                choice(
                    language.pick("Fundido", "Dissolve"),
                    Some(TransitionStyle::Dissolve)
                ),
            ]
            .spacing(6),
            row![
                choice(
                    language.pick("A negro", "Through black"),
                    Some(TransitionStyle::FadeThroughBlack)
                ),
                choice(
                    language.pick("Deslizar", "Slide"),
                    Some(TransitionStyle::SlideLeft)
                ),
            ]
            .spacing(6),
        ]
        .spacing(6)
        .into()
    }
}

pub(crate) fn heading(label: &str) -> Element<'_, Message> {
    text(label).size(13).color(style::MUTED).into()
}

fn control(
    label: &str,
    property: Property,
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    step: f32,
) -> Element<'_, Message> {
    let shown = if step < 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.0}")
    };
    row![
        text(label).size(12).width(76),
        slider(range, value, move |value| Message::Adjusting(
            property, value
        ))
        .step(step)
        .on_release(Message::Adjusted(property)),
        text(shown).size(12).width(44),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}
