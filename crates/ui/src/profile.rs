use crate::focus::button;
use crate::style;
use crate::texts::Language;
use contracts::{CaptionLook, EditorialProfileDto, HabitDto, PreferenceDto, TransitionStyle};
use iced::widget::{Column, Row, column, row, scrollable, text, text_editor, text_input};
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
    Save,
    Learned(Vec<PreferenceDto>),
    Use(HabitDto),
    Forget(HabitDto),
}

#[derive(Default)]
pub(crate) struct Profile {
    chosen: HashMap<Field, Vec<String>>,
    typing: HashMap<Field, String>,
    notes: text_editor::Content,
    learned: Vec<PreferenceDto>,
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
            Message::Learned(learned) => self.learned = learned,
            Message::Save | Message::Use(_) | Message::Forget(_) => {}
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
            text(pick(
                "Elige lo que encaje contigo. La IA lo usa para adaptar los borradores.",
                "Pick what fits you. The assistant uses it to adapt the drafts.",
            ))
            .size(12)
            .style(style::muted),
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
            .style(style::muted),
            text_editor(&self.notes)
                .on_action(Message::NotesEdited)
                .height(80)
                .size(13),
        ]
        .spacing(6);
        let save = button(text(pick("Guardar perfil", "Save profile")).size(13))
            .style(style::chosen)
            .on_press(Message::Save);
        column![
            scrollable(
                content
                    .push(notes)
                    .push(self.learned(language))
                    .padding([0, 12])
            )
            .height(Fill),
            save,
        ]
        .spacing(12)
        .into()
    }

    fn learned(&self, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let mut list = column![
            text(pick("Lo que he aprendido de ti", "What I learned from you")).size(13),
            text(pick(
                "Si corriges lo mismo en 5 vídeos exportados, los borradores siguientes ya lo traen. Los que marcas con «Me gusta» cuentan doble y los de «No me gusta» no cuentan. Todo se queda en tu equipo.",
                "When you correct the same thing in 5 exported videos, the next drafts include it. The ones you like count twice and the ones you dislike do not count. Everything stays on your computer.",
            ))
            .size(12)
            .style(style::muted),
        ]
        .spacing(6);
        if self.learned.is_empty() {
            list = list.push(text(pick("Todavía nada.", "Nothing yet.")).size(12));
        }
        for preference in &self.learned {
            let state = if preference.active {
                pick("Se aplica", "In use").to_owned()
            } else {
                format!("{} / {}", preference.seen, preference.needed)
            };
            let mut entry = row![
                text(described(&preference.habit, language))
                    .size(12)
                    .width(Fill),
                text(state).size(12).style(style::muted),
            ]
            .spacing(8)
            .align_y(Center);
            if !preference.active {
                entry = entry.push(
                    button(text(pick("Usar ya", "Use now")).size(12))
                        .style(style::quiet)
                        .on_press(Message::Use(preference.habit.clone())),
                );
            }
            list = list.push(
                entry.push(
                    button(text(pick("Olvidar", "Forget")).size(12))
                        .style(style::quiet)
                        .on_press(Message::Forget(preference.habit.clone())),
                ),
            );
        }
        list.into()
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

fn described(habit: &HabitDto, language: Language) -> String {
    let pick = |spanish, english| language.pick(spanish, english).to_owned();
    match habit {
        HabitDto::CaptionStyle(CaptionLook::Block) => {
            pick("Subtítulos en bloque", "Captions in blocks")
        }
        HabitDto::CaptionStyle(CaptionLook::Karaoke) => {
            pick("Subtítulos de karaoke", "Karaoke captions")
        }
        HabitDto::CaptionStyle(CaptionLook::Word) => {
            pick("Subtítulos palabra a palabra", "Word by word captions")
        }
        HabitDto::NoCaptions => pick("Sin subtítulos", "No captions"),
        HabitDto::NoTitles => pick("Sin títulos", "No titles"),
        HabitDto::Spelling { heard, written } => {
            let label = pick("Escribir", "Write");
            let instead = pick("en lugar de", "instead of");
            format!("{label} «{written}» {instead} «{heard}»")
        }
        HabitDto::Transition(TransitionStyle::Dissolve) => {
            pick("Fundido entre clips", "Dissolve between clips")
        }
        HabitDto::Transition(TransitionStyle::FadeThroughBlack) => pick(
            "Fundido a negro entre clips",
            "Fade through black between clips",
        ),
        HabitDto::Transition(TransitionStyle::SlideLeft) => {
            pick("Deslizar entre clips", "Slide between clips")
        }
        HabitDto::Transition(other) => {
            let name = other.name();
            let between = pick("entre clips", "between clips");
            format!("{} {between}", language.pick(name.spanish, name.english))
        }
    }
}

fn chip<'a>(label: String, active: bool, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn learned_habits_are_shown_and_can_be_forgotten() {
        let habit = HabitDto::CaptionStyle(CaptionLook::Karaoke);
        let mut profile = Profile::default();
        profile.update(Message::Learned(vec![PreferenceDto {
            habit: habit.clone(),
            seen: 2,
            needed: 5,
            active: false,
        }]));
        let mut screen = simulator(profile.learned(Language::Spanish));
        assert!(screen.find("Subtítulos de karaoke").is_ok());
        assert!(screen.find("2 / 5").is_ok());
        screen.click("Olvidar").unwrap();
        let messages: Vec<_> = screen.into_messages().collect();
        assert!(matches!(&messages[..], [Message::Forget(found)] if *found == habit));
    }
}
