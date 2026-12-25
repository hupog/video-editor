use crate::focus::button;
use crate::keys::{ACTIONS, Keys, is_dismissed};
use crate::style;
use crate::texts::Language;
use iced::keyboard::Event;
use iced::widget::{Column, column, row, scrollable, text};
use iced::{Center, Element, Fill};

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Listen(&'static str),
    Restore,
}

#[derive(Default)]
pub(crate) struct Shortcuts {
    pub(crate) keys: Keys,
    listening: Option<&'static str>,
}

impl Shortcuts {
    pub(crate) const fn new(keys: Keys) -> Self {
        Self {
            keys,
            listening: None,
        }
    }

    pub(crate) fn update(&mut self, message: &Message) {
        match message {
            Message::Listen(id) => self.listening = Some(id),
            Message::Restore => {
                self.listening = None;
                self.keys = Keys::default();
            }
        }
    }

    pub(crate) fn heard(&mut self, event: &Event) -> bool {
        let Some(id) = self.listening else {
            return false;
        };
        let changed = !is_dismissed(event) && self.keys.assign(id, event);
        if changed || is_dismissed(event) {
            self.listening = None;
        }
        changed
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let list = ACTIONS
            .iter()
            .fold(Column::new().spacing(4), |list, action| {
                let listening = self.listening == Some(action.id);
                let keys = if listening {
                    pick("Pulsa la tecla…", "Press the key…").into()
                } else {
                    self.keys.label(action, language)
                };
                let name = text(action.name(language)).size(13).width(Fill);
                let change = button(text(keys).size(12))
                    .width(150)
                    .style(style::toggle(listening))
                    .passes_keys(listening)
                    .on_press(Message::Listen(action.id));
                list.push(row![name, change].align_y(Center))
            });
        let help = pick(
            "Pulsa un atajo para cambiarlo. Si la tecla ya se usa, pasa a la acción nueva. Esc cancela.",
            "Press a shortcut to change it. A key that is already in use moves to the new action. Esc cancels.",
        );
        column![
            text(help).size(12).style(style::muted),
            scrollable(list.padding([0, 12])).height(Fill),
            button(text(pick("Volver a los habituales", "Restore the usual ones")).size(12))
                .style(style::quiet)
                .on_press_maybe((self.keys != Keys::default()).then_some(Message::Restore)),
        ]
        .spacing(12)
        .into()
    }
}
