use crate::style;
use crate::texts::Language;
use contracts::EditorialProfileDto;
use iced::widget::{
    Column, Row, button, checkbox, column, container, row, scrollable, text, text_editor,
    text_input,
};
use iced::{Center, Element, Fill};
use std::collections::HashMap;

type Label = (&'static str, &'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    Content,
    Audience,
    Goal,
    Context,
    Tone,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Toggled(Field, String),
    OtherOpened(Field),
    OtherTyped(Field, String),
    OtherAdded(Field),
    NotesEdited(text_editor::Action),
    ConsentChanged(bool),
    Save,
}

#[derive(Default)]
pub(crate) struct Profile {
    chosen: HashMap<Field, Vec<String>>,
    typing: HashMap<Field, String>,
    notes: text_editor::Content,
    pub(crate) consent: bool,
}

const FIELDS: [Field; 5] = [
    Field::Content,
    Field::Audience,
    Field::Goal,
    Field::Context,
    Field::Tone,
];

impl Field {
    const fn title(self) -> Label {
        match self {
            Self::Content => ("Tipo de contenido", "Type of content"),
            Self::Audience => ("Público", "Audience"),
            Self::Goal => ("Objetivo", "Goal"),
            Self::Context => ("Contexto", "Context"),
            Self::Tone => ("Tono", "Tone"),
        }
    }

    const fn options(self) -> &'static [Label] {
        match self {
            Self::Content => &[
                ("Testimonios", "Testimonials"),
                ("Demo de producto", "Product demo"),
                ("Tutorial", "Tutorial"),
                ("Anuncio", "Ad"),
                ("Entrevista", "Interview"),
                ("Evento", "Event"),
                ("Consejos", "Tips"),
                ("Vlog", "Vlog"),
            ],
            Self::Audience => &[
                ("Clientes", "Customers"),
                ("Posibles clientes", "Prospects"),
                ("Empresas", "Businesses"),
                ("Directivos", "Executives"),
                ("Equipo interno", "Internal team"),
                ("Jóvenes", "Young people"),
                ("Público general", "General public"),
            ],
            Self::Goal => &[
                ("Vender", "Sell"),
                ("Conseguir contactos", "Get leads"),
                ("Dar a conocer la marca", "Brand awareness"),
                ("Enseñar", "Teach"),
                ("Informar", "Inform"),
                ("Entretener", "Entertain"),
                ("Captar talento", "Hire talent"),
            ],
            Self::Context => &[
                ("Trabajo", "Work"),
                ("Instagram", "Instagram"),
                ("TikTok", "TikTok"),
                ("LinkedIn", "LinkedIn"),
                ("YouTube", "YouTube"),
                ("Web o correo", "Website or email"),
                ("Presentación", "Presentation"),
                ("Personal", "Personal"),
            ],
            Self::Tone => &[
                ("Cercano", "Friendly"),
                ("Profesional", "Professional"),
                ("Divertido", "Fun"),
                ("Inspirador", "Inspiring"),
                ("Directo", "Direct"),
                ("Emotivo", "Emotional"),
            ],
        }
    }
}

fn is(option: Label, value: &str) -> bool {
    option.0 == value || option.1 == value
}

impl Profile {
    pub(crate) fn load(&mut self, profile: EditorialProfileDto) {
        self.chosen = HashMap::from([
            (Field::Content, profile.content_types),
            (Field::Audience, profile.audiences),
            (Field::Goal, profile.goals),
            (Field::Context, profile.contexts),
            (Field::Tone, profile.tones),
        ]);
        self.notes = text_editor::Content::with_text(&profile.notes);
    }

    pub(crate) fn finished(&mut self) -> EditorialProfileDto {
        for field in FIELDS {
            self.add_other(field);
        }
        let list = |field| self.chosen.get(&field).cloned().unwrap_or_default();
        EditorialProfileDto {
            content_types: list(Field::Content),
            audiences: list(Field::Audience),
            goals: list(Field::Goal),
            contexts: list(Field::Context),
            tones: list(Field::Tone),
            notes: self.notes.text().trim().into(),
        }
    }

    pub(crate) fn update(&mut self, message: Message) {
        match message {
            Message::Toggled(field, value) => {
                let known = field.options().iter().find(|option| is(**option, &value));
                let chosen = self.chosen.entry(field).or_default();
                let before = chosen.len();
                chosen.retain(|other| {
                    *other != value && known.is_none_or(|option| !is(*option, other))
                });
                if chosen.len() == before {
                    chosen.push(value);
                }
            }
            Message::OtherOpened(field) => {
                if self.typing.remove(&field).is_none() {
                    self.typing.insert(field, String::new());
                }
            }
            Message::OtherTyped(field, value) => {
                self.typing.insert(field, value);
            }
            Message::OtherAdded(field) => self.add_other(field),
            Message::NotesEdited(action) => self.notes.perform(action),
            Message::ConsentChanged(_) | Message::Save => {}
        }
    }

    fn add_other(&mut self, field: Field) {
        let Some(value) = self.typing.remove(&field) else {
            return;
        };
        let value = value.trim();
        let chosen = self.chosen.entry(field).or_default();
        if !value.is_empty() && !chosen.iter().any(|other| other == value) {
            chosen.push(value.into());
        }
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let mut content = column![
            text(pick("Tu perfil", "Your profile")).size(18),
            text(pick(
                "Elige lo que encaje contigo. La IA lo usa para adaptar los borradores.",
                "Pick what fits you. The assistant uses it to adapt the drafts.",
            ))
            .size(12)
            .color(style::MUTED),
        ]
        .spacing(16);
        for field in FIELDS {
            content = content.push(self.field(field, language));
        }
        let notes = column![
            text(pick(
                "Algo más que deba saber (marca, producto, palabras que evitar…)",
                "Anything else to know (brand, product, words to avoid…)",
            ))
            .size(12)
            .color(style::MUTED),
            text_editor(&self.notes)
                .on_action(Message::NotesEdited)
                .height(80)
                .size(13),
        ]
        .spacing(6);
        let cloud = checkbox(self.consent)
            .label(pick(
                "Permitir enviar textos y miniaturas a la IA en la nube",
                "Allow sending text and thumbnails to the cloud assistant",
            ))
            .on_toggle(Message::ConsentChanged)
            .size(16)
            .text_size(12);
        let save = button(text(pick("Guardar perfil", "Save profile")).size(13))
            .style(style::chosen)
            .on_press(Message::Save);
        let page = column![
            scrollable(content.push(notes).push(cloud).padding([0, 12])).height(Fill),
            save,
        ]
        .spacing(12);
        container(page)
            .padding(16)
            .width(430)
            .height(Fill)
            .style(style::panel)
            .into()
    }

    fn field(&self, field: Field, language: Language) -> Element<'_, Message> {
        let (spanish, english) = field.title();
        let none = Vec::new();
        let chosen = self.chosen.get(&field).unwrap_or(&none);
        let known = field.options().iter().map(|option| {
            let active = chosen.iter().any(|value| is(*option, value));
            (language.pick(option.0, option.1).to_owned(), active)
        });
        let own = chosen
            .iter()
            .filter(|value| !field.options().iter().any(|option| is(*option, value)))
            .map(|value| (value.clone(), true));
        let chips = known
            .chain(own)
            .fold(Row::new().spacing(6), |list, (label, active)| {
                list.push(chip(label.clone(), active, Message::Toggled(field, label)))
            });
        let typing = self.typing.get(&field);
        let chips = chips.push(chip(
            language.pick("Otro…", "Other…").into(),
            typing.is_some(),
            Message::OtherOpened(field),
        ));
        let mut view = Column::new()
            .spacing(6)
            .push(text(language.pick(spanish, english)).size(13))
            .push(chips.wrap().vertical_spacing(6));
        if let Some(value) = typing {
            view = view.push(
                row![
                    text_input(
                        language.pick("Escríbelo y pulsa Intro", "Type it and press Enter"),
                        value,
                    )
                    .on_input(move |value| Message::OtherTyped(field, value))
                    .on_submit(Message::OtherAdded(field))
                    .size(13),
                    button(text(language.pick("Añadir", "Add")).size(12))
                        .style(style::quiet)
                        .on_press(Message::OtherAdded(field)),
                ]
                .spacing(6)
                .align_y(Center),
            );
        }
        view.into()
    }
}

fn chip<'a>(label: String, active: bool, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}
