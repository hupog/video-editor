mod eyedropper;
mod lines;
mod step;
#[cfg(test)]
mod tests;

pub(crate) use eyedropper::eyedropper;

use crate::editor;
use crate::focus::{button, choices, slider};
use crate::inspector::heading;
use crate::style;
use crate::texts::Language;
use contracts::{
    CameraLogDto, ClipDto, ColorLineDto, ColorLookDto, ColorSourceDto, ColorStepDto, CompareDto,
    Result, StillDto, ToneDto, Words,
};
use iced::widget::{Column, Row, column, row, text, text_input};
use iced::{Center, Element, Fill};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Looks,
    Match,
    Compare,
    Camera,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<(Vec<ColorLookDto>, Vec<StillDto>)>),
    Moved(Vec<ColorStepDto>),
    Settled,
    Chosen(Vec<ColorStepDto>),
    Opened(Option<Uuid>),
    Line(ColorLineDto),
    Unfolded(Part),
    Shown(Option<Uuid>),
    Picking(Option<Uuid>),
    Aimed([f32; 2]),
    PickedAt([f32; 2]),
    Picked(Uuid, Uuid, Result<ToneDto>),
    Follow(Uuid),
    Balance,
    Match(ColorSourceDto),
    Strength(f32),
    Use(String),
    Named(String),
    Save,
    Forget(String),
    Compare(Option<CompareDto>),
    Compared(Result<()>),
    StillNamed(String),
    KeepStill,
    ForgetStill(String),
    Camera(CameraLogDto),
}

#[derive(Clone, Debug)]
pub(crate) struct Coloring {
    pub(crate) looks: Vec<ColorLookDto>,
    pub(crate) stills: Vec<StillDto>,
    pub(crate) others: Vec<(Uuid, String)>,
    pub(crate) name: String,
    pub(crate) still_name: String,
    pub(crate) strength: f32,
    pub(crate) compared: Option<CompareDto>,
    pub(crate) opened: Option<Uuid>,
    pub(crate) draft: Option<Vec<ColorStepDto>>,
    pub(crate) shown: Option<Uuid>,
    pub(crate) picking: Option<Uuid>,
    pub(crate) aim: [f32; 2],
    tones: ColorLineDto,
    changes: ColorLineDto,
    unfolded: Option<Part>,
    pub(crate) watching: bool,
}

impl Default for Coloring {
    fn default() -> Self {
        Self {
            looks: Vec::new(),
            stills: Vec::new(),
            others: Vec::new(),
            name: String::new(),
            still_name: String::new(),
            strength: 100.0,
            compared: None,
            opened: None,
            draft: None,
            shown: None,
            picking: None,
            aim: [0.5; 2],
            tones: ColorLineDto::Light,
            changes: ColorLineDto::HueSaturation,
            unfolded: None,
            watching: false,
        }
    }
}

type View<'a> = Element<'a, editor::Message>;

const fn send(message: Message) -> editor::Message {
    editor::Message::Coloring(message)
}

const fn said(words: Words, language: Language) -> &'static str {
    language.pick(words.spanish, words.english)
}

fn small<'a>(
    label: impl text::IntoFragment<'a>,
    active: bool,
    message: Option<Message>,
) -> View<'a> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::toggle(active))
        .on_press_maybe(message.map(send))
        .into()
}

fn list<'a>(buttons: impl IntoIterator<Item = View<'a>>) -> View<'a> {
    choices(Row::new().extend(buttons).spacing(4).wrap()).into()
}

fn hint(words: &str) -> View<'_> {
    text(words).size(11).style(style::muted).width(Fill).into()
}

fn named<'a>(
    label: &'a str,
    value: &'a str,
    typed: fn(String) -> Message,
    save: Message,
    language: Language,
) -> View<'a> {
    let save = (!value.trim().is_empty()).then_some(save);
    row![
        text_input(label, value)
            .on_input(move |name| send(typed(name)))
            .on_submit_maybe(save.clone().map(send))
            .size(12),
        small(language.pick("Guardar", "Save"), false, save),
    ]
    .spacing(4)
    .align_y(Center)
    .into()
}

pub(crate) fn source_name(name: &str, still: bool, language: Language) -> String {
    if still {
        format!("{}: {name}", language.pick("Imagen", "Still"))
    } else {
        name.into()
    }
}

impl Coloring {
    pub(crate) fn steps<'a>(&'a self, clip: &'a ClipDto) -> &'a [ColorStepDto] {
        self.draft.as_ref().unwrap_or(&clip.color_steps)
    }

    pub(crate) const fn choose_line(&mut self, line: ColorLineDto) {
        if line.is_tone() {
            self.tones = line;
        } else {
            self.changes = line;
        }
    }

    pub(crate) fn unfold(&mut self, part: Part) {
        self.unfolded = (self.unfolded != Some(part)).then_some(part);
    }

    fn folded<'a>(
        &self,
        part: Part,
        label: &'a str,
        content: impl FnOnce() -> Vec<View<'a>>,
    ) -> View<'a> {
        let is_open = self.unfolded == Some(part);
        let opener = button(row![
            text(label).size(12).width(Fill),
            text(if is_open { "▴" } else { "▾" }).size(12)
        ])
        .padding([4, 8])
        .width(Fill)
        .style(style::quiet)
        .on_press(send(Message::Unfolded(part)));
        let shown = if is_open { content() } else { Vec::new() };
        column![opener].extend(shown).spacing(6).into()
    }

    pub(crate) fn panel<'a>(
        &'a self,
        clip: &'a ClipDto,
        has: &dyn Fn(&str) -> bool,
        language: Language,
    ) -> Vec<View<'a>> {
        let mut content = Vec::new();
        if has("color.balance") {
            let label = language.pick("Equilibrar color y luz", "Balance color and light");
            content.push(small(label, false, Some(Message::Balance)));
        }
        let parts = [
            "color.steps",
            "color.curves",
            "color.hue-curves",
            "color.tone",
        ];
        if parts.iter().any(|part| has(part)) {
            content.extend(self.step_list(clip, has, language));
        }
        content.extend(self.shared(has, language, true));
        if has("color.compare") {
            let label = language.pick("Comparar", "Compare");
            content.push(self.folded(Part::Compare, label, || self.comparing(language)));
        }
        if has("color.camera") {
            let label = language.pick("Grabación de cámara (log)", "Camera recording (log)");
            let camera = clip.camera;
            content.push(self.folded(Part::Camera, label, || cameras(Some(camera), language)));
        }
        if !content.is_empty() {
            content.insert(0, heading(language.pick("Color de cine", "Cinema color")));
        }
        content
    }

    pub(crate) fn together(
        &self,
        count: usize,
        has: &dyn Fn(&str) -> bool,
        language: Language,
    ) -> Option<View<'_>> {
        let mut content = self.shared(has, language, false);
        if has("color.camera") {
            let label = language.pick("Grabación de cámara (log)", "Camera recording (log)");
            content.push(self.folded(Part::Camera, label, || cameras(None, language)));
        }
        if content.is_empty() {
            return None;
        }
        let title = match language {
            Language::Spanish => format!("Color de {count} clips"),
            Language::English => format!("Color of {count} clips"),
        };
        let title = text(title).size(13).style(style::muted);
        Some(column![title].extend(content).spacing(6).padding(12).into())
    }

    fn shared<'a>(
        &'a self,
        has: &dyn Fn(&str) -> bool,
        language: Language,
        is_single: bool,
    ) -> Vec<View<'a>> {
        let mut content = Vec::new();
        if has("color.looks") {
            let label = language.pick("Estilos de color", "Color looks");
            content.push(self.folded(Part::Looks, label, || self.choosing(language, is_single)));
        }
        if has("color.match") {
            let label = language.pick("Igualar color con…", "Match color with…");
            content.push(self.folded(Part::Match, label, || self.matching(language)));
        }
        content
    }

    fn choosing(&self, language: Language, is_single: bool) -> Vec<View<'_>> {
        let strength = row![
            text(language.pick("Fuerza", "Strength")).size(12).width(76),
            slider(5.0..=100.0, self.strength, |value| {
                send(Message::Strength(value))
            })
            .step(5.0),
            text(format!("{:.0}", self.strength)).size(12).width(44),
        ]
        .spacing(8)
        .align_y(Center);
        let (ready, own): (Vec<_>, Vec<_>) = self.looks.iter().partition(|look| !look.is_own());
        let using = |look: &ColorLookDto| Some(Message::Use(look.content.clone()));
        let ready = ready.into_iter().map(|look| {
            let label = match language {
                Language::Spanish => &look.name,
                Language::English => look.english.as_ref().unwrap_or(&look.name),
            };
            small(label, false, using(look))
        });
        let mut content = vec![strength.into(), list(ready)];
        for look in own {
            let forget = Message::Forget(look.name.clone());
            let chosen = row![
                small(&look.name, false, using(look)),
                small("✕", false, Some(forget)),
            ];
            content.push(chosen.spacing(4).into());
        }
        if is_single {
            let label = language.pick("Nombre para guardar este color", "Name to save this color");
            content.push(named(
                label,
                &self.name,
                Message::Named,
                Message::Save,
                language,
            ));
        }
        content.push(hint(language.pick(
            "El estilo cambia el anterior y respeta tus pasos.",
            "The look replaces the last one and keeps your steps.",
        )));
        content
    }

    fn matching(&self, language: Language) -> Vec<View<'_>> {
        let stills = self.stills.iter().map(|still| {
            let source = ColorSourceDto::Still(still.name.clone());
            let label = source_name(&still.name, true, language);
            small(label, false, Some(Message::Match(source)))
        });
        let clips = self.others.iter().map(|(clip, name)| {
            let source = ColorSourceDto::Clip(*clip);
            small(name, false, Some(Message::Match(source)))
        });
        let sources: Vec<_> = stills.chain(clips).collect();
        if sources.is_empty() {
            return vec![hint(language.pick(
                "Hace falta otro clip de vídeo o una imagen guardada en Comparar.",
                "Another video clip or a still saved in Compare is needed.",
            ))];
        }
        vec![
            list(sources),
            hint(language.pick(
                "Crea un paso con curvas que puedes cambiar.",
                "It creates a step with curves that you can change.",
            )),
        ]
    }

    fn comparing(&self, language: Language) -> Vec<View<'_>> {
        let chosen = |still: Option<&str>| {
            let current = self.compared.as_ref();
            let is_on = current.is_some_and(|own| own.still.as_deref() == still);
            let next = (!is_on).then(|| CompareDto {
                still: still.map(Into::into),
                split: current.map_or(0.5, |own| own.split),
            });
            (is_on, Some(Message::Compare(next)))
        };
        let (is_on, message) = chosen(None);
        let label = language.pick("Antes y después", "Before and after");
        let mut content = vec![small(label, is_on, message)];
        for still in &self.stills {
            let (is_on, message) = chosen(Some(&still.name));
            let forget = Message::ForgetStill(still.name.clone());
            let chosen = row![
                small(source_name(&still.name, true, language), is_on, message),
                small("✕", false, Some(forget)),
            ];
            content.push(chosen.spacing(4).into());
        }
        let label = language.pick(
            "Nombre para guardar esta imagen",
            "Name to save this picture",
        );
        content.push(named(
            label,
            &self.still_name,
            Message::StillNamed,
            Message::KeepStill,
            language,
        ));
        content
    }

    pub(crate) fn divider(&self, language: Language) -> Option<View<'_>> {
        let compared = self.compared.as_ref()?;
        let label = match &compared.still {
            None => language.pick("Antes | Después", "Before | After").into(),
            Some(still) => format!("{still} | {}", language.pick("Ahora", "Now")),
        };
        let moved = compared.clone();
        let divided = move |split| {
            let still = moved.still.clone();
            send(Message::Compare(Some(CompareDto { still, split })))
        };
        let bar = row![
            text(label).size(12),
            slider(0.0..=1.0, compared.split, divided).step(0.01),
            small("✕", false, Some(Message::Compare(None))),
        ];
        Some(bar.spacing(8).align_y(Center).into())
    }
}

fn cameras<'a>(current: Option<CameraLogDto>, language: Language) -> Vec<View<'a>> {
    let known = CameraLogDto::ALL.into_iter().map(|camera| {
        let is_on = current == Some(camera);
        small(
            said(camera.name(), language),
            is_on,
            Some(Message::Camera(camera)),
        )
    });
    vec![
        list(known),
        hint(language.pick(
            "Elígela solo si grabaste en log: la imagen se ve gris y apagada.",
            "Choose it only if you recorded in log: the picture looks gray and flat.",
        )),
    ]
}

pub(crate) fn section<'a>(title: &'a str, content: Vec<View<'a>>) -> View<'a> {
    Column::new()
        .push(heading(title))
        .extend(content)
        .spacing(6)
        .into()
}
