use super::{Inspected, Property, control, heading};
use crate::editor::Message;
use crate::focus::button;
use crate::style;
use crate::texts::Language;
use contracts::{ClipKind, SteadyDto, TimelineCommandDto};
use iced::widget::{Row, text};
use iced::{Element, Fill};

pub(crate) const fn steadied(is_too_shaky: bool, language: Language) -> &'static str {
    if is_too_shaky {
        language.pick(
            "Este clip se mueve demasiado: se ha quitado el temblor que cabe sin acercar más la imagen.",
            "This clip moves too much: the shake was removed as far as it fits without zooming in more.",
        )
    } else {
        language.pick("Clip estabilizado.", "Clip stabilised.")
    }
}

fn told<'a>(words: String) -> Element<'a, Message> {
    let words = text(words).size(11).style(style::muted).width(Fill);
    words.into()
}

fn press<'a>(label: &'static str, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::quiet)
        .on_press(message)
        .into()
}

impl Inspected {
    pub(super) const fn set_steadiness(&mut self, percent: f32) {
        if let Some(steady) = &mut self.source.details.steady {
            steady.strength_percent = percent;
        }
    }

    pub(super) fn steadiness_command(&self) -> TimelineCommandDto {
        let steady = self.source.details.steady;
        TimelineCommandDto::SetSteadiness {
            clip: self.clip,
            strength_percent: steady.map(|own| own.strength_percent),
        }
    }

    pub(super) fn steadiness(&self, language: Language) -> Vec<Element<'_, Message>> {
        let is_filmed = matches!(self.source.kind, ClipKind::Asset { .. });
        if !is_filmed || !self.has("effect.stabilise") {
            return Vec::new();
        }
        let title = heading(language.pick("Estabilizar", "Stabilise"));
        let Some(steady) = self.source.details.steady else {
            let start = Message::Stabilise(self.clip, SteadyDto::USUAL_STRENGTH);
            return vec![
                title,
                press(
                    language.pick("Quitar el temblor", "Remove the shake"),
                    start,
                ),
                told(
                    language
                        .pick(
                            "Mide el movimiento de la cámara y acerca la imagen lo justo para tapar los bordes.",
                            "Measures how the camera moves and zooms in just enough to hide the borders.",
                        )
                        .into(),
                ),
            ];
        };
        let strength = control(
            language.pick("Fuerza", "Strength"),
            Property::Steadiness,
            1.0..=100.0,
            steady.strength_percent,
            1.0,
        );
        let mut content = vec![title, strength];
        let off = Message::Edit(TimelineCommandDto::SetSteadiness {
            clip: self.clip,
            strength_percent: None,
        });
        let again = (!steady.is_measured).then(|| {
            press(
                language.pick("Medir otra vez", "Measure again"),
                Message::Stabilise(self.clip, steady.strength_percent),
            )
        });
        let buttons = Row::new()
            .extend(again)
            .push(press(language.pick("Dejar como estaba", "Turn off"), off))
            .spacing(6);
        content.push(buttons.wrap().into());
        content.push(told(if steady.is_measured {
            let zoom = language.pick("Imagen acercada al", "Picture zoomed to");
            format!("{zoom} {:.0} %", steady.zoom_percent)
        } else {
            language
                .pick(
                    "Falta medir una parte de este clip, así que ahí conserva el temblor.",
                    "Part of this clip is not measured, so the shake stays there.",
                )
                .into()
        }));
        if steady.is_measured && steady.is_too_shaky {
            content.push(told(steadied(true, language).into()));
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{pressed, tall, zooming};
    use super::*;
    use uuid::Uuid;

    fn filmed(steady: Option<SteadyDto>) -> Inspected {
        let mut inspected = zooming();
        inspected.source.kind = ClipKind::Asset {
            asset_id: Uuid::nil(),
            source_start_ticks: 0,
        };
        inspected.text = None;
        inspected.source.details.steady = steady;
        inspected
    }

    #[test]
    fn a_clip_is_steadied_adjusted_measured_again_and_left_as_it_was() {
        let started = pressed(&filmed(None), 0, "Quitar el temblor");
        assert!(matches!(started[..], [Message::Stabilise(_, percent)] if percent > 49.0));
        let steady = SteadyDto {
            strength_percent: 50.0,
            zoom_percent: 107.0,
            is_measured: true,
            is_too_shaky: false,
        };
        let mut inspected = filmed(Some(steady));
        assert!(tall(&inspected, 0).find("Imagen acercada al 107 %").is_ok());
        assert!(tall(&inspected, 0).find("Medir otra vez").is_err());
        inspected.set(Property::Steadiness, 80.0);
        assert!(matches!(
            inspected.command(Property::Steadiness, 0),
            Some(TimelineCommandDto::SetSteadiness { strength_percent: Some(percent), .. })
                if percent > 79.0
        ));
        let off = pressed(&inspected, 0, "Dejar como estaba");
        assert!(matches!(
            off[..],
            [Message::Edit(TimelineCommandDto::SetSteadiness {
                strength_percent: None,
                ..
            })]
        ));
        let longer = filmed(Some(SteadyDto {
            is_measured: false,
            ..steady
        }));
        let again = pressed(&longer, 0, "Medir otra vez");
        assert!(matches!(again[..], [Message::Stabilise(..)]));
        let shaky = filmed(Some(SteadyDto {
            is_too_shaky: true,
            ..steady
        }));
        let warned = steadied(true, Language::Spanish);
        assert!(tall(&shaky, 0).find(warned).is_ok());
    }
}
