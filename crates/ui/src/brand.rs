use crate::SharedServices;
use crate::editor;
use crate::focus::{button, choices, slider};
use crate::style;
use crate::texts::Language;
use contracts::{
    BRAND_EXTENSION, BrandColorDto, BrandFileDto, BrandFileKindDto, BrandKitDto, BrandTemplateDto,
    CaptionLook, CornerDto, Result, ServiceError, TextStyleDto, TimelineCommandDto, TimelineDto,
};
use iced::widget::{Column, Row, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill, Task};
use std::path::PathBuf;
use std::sync::Arc;

const BASIC_COLORS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [20, 20, 24],
    [255, 213, 46],
    [255, 122, 48],
    [240, 66, 82],
    [120, 220, 130],
    [72, 156, 255],
    [178, 120, 255],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Font,
    Logo,
    Intro,
    Outro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Color(usize),
    Font(usize),
    Logo(usize),
    Template(usize),
    Intro,
    Outro,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<BrandKitDto>),
    Named(String),
    ColorAdded,
    ColorNamed(usize, String),
    ColorTyped(usize, String),
    Removed(Part),
    MadeFirst(Part),
    FileAsked(Slot),
    FileChosen(Slot, Option<PathBuf>),
    FileAdded(Slot, Result<BrandFileDto>),
    CornerChosen(CornerDto),
    LogoSized(f32),
    TemplateAdded(&'static str),
    TemplateOpened(usize),
    TemplateNamed(usize, String),
    TemplateChanged(usize, TextStyleDto),
    CaptionsChosen(usize, CaptionLook),
    Save,
    Saved(Result<()>),
    ImportAsked,
    PackageChosen(Option<PathBuf>),
    ImportAnswered(bool),
    Imported(Result<BrandKitDto>),
    ExportAsked,
    ExportChosen(Option<PathBuf>),
    Exported(Result<()>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Done {
    Saved,
    Imported,
    Exported,
}

#[derive(Default)]
pub(crate) struct Brand {
    kit: BrandKitDto,
    saved: BrandKitDto,
    typed: Vec<String>,
    open: Option<usize>,
    package: Option<PathBuf>,
    busy: bool,
    done: Option<Done>,
    failure: Option<ServiceError>,
}

fn written([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

fn read(typed: &str) -> Option<[u8; 3]> {
    let digits = typed.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let part = |from| u8::from_str_radix(&digits[from..from + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

fn to_front<T>(list: &mut [T], index: usize) {
    if index < list.len() {
        list[..=index].rotate_right(1);
    }
}

fn free_name(base: &str, is_used: impl Fn(&str) -> bool) -> String {
    let mut names = (1..).map(|number| format!("{base} {number}"));
    names.find(|name| !is_used(name)).unwrap_or_default()
}

fn add_once(files: &mut Vec<BrandFileDto>, file: BrandFileDto) {
    if files.iter().all(|known| known.file != file.file) {
        files.push(file);
    }
}

impl Brand {
    pub(crate) fn load(services: &SharedServices) -> Task<Message> {
        let services = Arc::clone(services);
        Task::perform(async move { services.brand().await }, Message::Loaded)
    }

    fn show(&mut self, kit: BrandKitDto) {
        let colors = kit.colors.iter();
        self.typed = colors.map(|color| written(color.value)).collect();
        self.saved = kit.clone();
        self.kit = kit;
        self.open = None;
    }

    fn has_changes(&self) -> bool {
        self.kit != self.saved
    }

    pub(crate) fn update(&mut self, services: &SharedServices, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(Ok(kit)) => {
                if !self.has_changes() {
                    self.show(kit);
                }
            }
            Message::FileAdded(slot, Ok(file)) => {
                self.busy = false;
                self.put(slot, file);
            }
            Message::Saved(Ok(())) => {
                self.saved = self.kit.clone();
                self.finished(Done::Saved);
            }
            Message::PackageChosen(Some(path)) => {
                self.package = Some(path);
                if self.kit.is_empty() {
                    return Task::done(Message::ImportAnswered(true));
                }
            }
            Message::Imported(Ok(kit)) => {
                self.show(kit);
                self.finished(Done::Imported);
            }
            Message::Exported(Ok(())) => self.finished(Done::Exported),
            Message::Loaded(Err(error))
            | Message::FileAdded(_, Err(error))
            | Message::Saved(Err(error))
            | Message::Imported(Err(error))
            | Message::Exported(Err(error)) => {
                self.busy = false;
                self.done = None;
                self.failure = Some(error);
            }
            work @ (Message::FileAsked(_)
            | Message::FileChosen(_, Some(_))
            | Message::Save
            | Message::ImportAsked
            | Message::ImportAnswered(_)
            | Message::ExportAsked
            | Message::ExportChosen(Some(_))) => return self.work(Arc::clone(services), work),
            other => self.change(other),
        }
        Task::none()
    }

    fn work(&mut self, services: SharedServices, message: Message) -> Task<Message> {
        let shown = |path: PathBuf| path.to_string_lossy().into_owned();
        match message {
            Message::FileAsked(slot) => {
                self.failure = None;
                Task::perform(choose_file(slot), move |path| {
                    Message::FileChosen(slot, path)
                })
            }
            Message::FileChosen(slot, Some(path)) => {
                self.busy = true;
                let path = shown(path);
                Task::perform(
                    async move { services.add_brand_file(slot.kind(), path).await },
                    move |added| Message::FileAdded(slot, added),
                )
            }
            Message::Save => {
                let kit = self.kit.clone();
                Task::perform(
                    async move { services.save_brand_kit(kit).await },
                    Message::Saved,
                )
            }
            Message::ImportAsked => Task::perform(choose_package(), Message::PackageChosen),
            Message::ImportAnswered(accepted) => {
                let Some(path) = self.package.take().filter(|_| accepted) else {
                    return Task::none();
                };
                self.busy = true;
                let path = shown(path);
                Task::perform(
                    async move { services.import_brand(path).await },
                    Message::Imported,
                )
            }
            Message::ExportAsked => Task::perform(choose_destination(), Message::ExportChosen),
            Message::ExportChosen(Some(path)) => {
                self.busy = true;
                let path = shown(path);
                Task::perform(
                    async move { services.export_brand(path).await },
                    Message::Exported,
                )
            }
            _ => Task::none(),
        }
    }

    fn finished(&mut self, done: Done) {
        self.busy = false;
        self.failure = None;
        self.done = Some(done);
    }

    fn put(&mut self, slot: Slot, file: BrandFileDto) {
        self.done = None;
        match slot {
            Slot::Font => add_once(&mut self.kit.fonts, file),
            Slot::Logo => add_once(&mut self.kit.logos, file),
            Slot::Intro => self.kit.intro = Some(file),
            Slot::Outro => self.kit.outro = Some(file),
        }
    }

    fn change(&mut self, message: Message) {
        self.done = None;
        let kit = &mut self.kit;
        match message {
            Message::Named(name) => kit.name = name,
            Message::ColorAdded => {
                let is_used = |name: &str| kit.colors.iter().any(|color| color.name == name);
                let name = free_name("Color", is_used);
                let value = BASIC_COLORS[kit.colors.len() % BASIC_COLORS.len()];
                kit.colors.push(BrandColorDto { name, value });
                self.typed.push(written(value));
            }
            Message::ColorNamed(index, name) => {
                if let Some(color) = kit.colors.get_mut(index) {
                    color.name = name;
                }
            }
            Message::ColorTyped(index, typed) => {
                if let (Some(color), Some(value)) = (kit.colors.get_mut(index), read(&typed)) {
                    color.value = value;
                }
                if let Some(known) = self.typed.get_mut(index) {
                    *known = typed;
                }
            }
            Message::Removed(part) => self.remove(part),
            Message::MadeFirst(Part::Logo(index)) => to_front(&mut kit.logos, index),
            Message::MadeFirst(Part::Template(index)) => {
                to_front(&mut kit.templates, index);
                self.open = None;
            }
            Message::CornerChosen(corner) => kit.corner = corner,
            Message::LogoSized(percent) => kit.logo_size = percent / 100.0,
            Message::TemplateAdded(base) => {
                let is_used = |name: &str| kit.templates.iter().any(|own| own.name == name);
                self.open = Some(kit.templates.len());
                kit.templates.push(BrandTemplateDto {
                    name: free_name(base, is_used),
                    style: TextStyleDto::default(),
                    captions: CaptionLook::Block,
                });
            }
            Message::TemplateOpened(index) => {
                self.open = (self.open != Some(index)).then_some(index);
            }
            Message::TemplateNamed(index, name) => {
                if let Some(template) = kit.templates.get_mut(index) {
                    template.name = name;
                }
            }
            Message::TemplateChanged(index, style) => {
                if let Some(template) = kit.templates.get_mut(index) {
                    template.style = style;
                }
            }
            Message::CaptionsChosen(index, look) => {
                if let Some(template) = kit.templates.get_mut(index) {
                    template.captions = look;
                }
            }
            _ => {}
        }
    }

    fn remove(&mut self, part: Part) {
        let kit = &mut self.kit;
        match part {
            Part::Color(index) if index < kit.colors.len() => {
                kit.colors.remove(index);
                self.typed.remove(index);
            }
            Part::Font(index) if index < kit.fonts.len() => {
                let gone = kit.fonts.remove(index);
                for template in &mut kit.templates {
                    let font = &mut template.style.font;
                    font.take_if(|font| font.file == gone.file);
                }
            }
            Part::Logo(index) if index < kit.logos.len() => {
                kit.logos.remove(index);
            }
            Part::Template(index) if index < kit.templates.len() => {
                kit.templates.remove(index);
                self.open = None;
            }
            Part::Intro => kit.intro = None,
            Part::Outro => kit.outro = None,
            Part::Color(_) | Part::Font(_) | Part::Logo(_) | Part::Template(_) => {}
        }
    }

    pub(crate) fn page(&self, language: Language) -> Element<'_, Message> {
        let content = column![
            note(language.pick(
                "Se aplica sola a los vídeos nuevos y a los borradores de la IA. En cada vídeo se puede quitar.",
                "It is applied to new videos and AI drafts. It can be removed in each video.",
            )),
            text_input(
                language.pick("Nombre de la marca", "Brand name"),
                &self.kit.name
            )
            .on_input(Message::Named)
            .size(13),
            self.colors(language),
            self.fonts(language),
            self.logos(language),
            self.bookend(Slot::Intro, language),
            self.bookend(Slot::Outro, language),
            self.templates(language),
        ]
        .spacing(14);
        column![
            scrollable(content.padding([0, 12])).height(Fill),
            self.actions(language)
        ]
        .spacing(10)
        .into()
    }

    fn question(language: Language) -> Element<'static, Message> {
        let answer = |label, accepted| action(label, Some(Message::ImportAnswered(accepted)));
        column![
            note(language.pick(
                "Tu kit actual se cambiará por el del archivo. Los vídeos ya hechos no cambian.",
                "Your current kit will be replaced by the one in the file. Finished videos do not change.",
            )),
            row![
                answer(language.pick("Cambiar mi kit", "Replace my kit"), true),
                answer(language.pick("Cancelar", "Cancel"), false),
            ]
            .spacing(6),
        ]
        .spacing(6)
        .into()
    }

    fn state(&self, language: Language) -> Option<String> {
        let state = if self.busy {
            language.pick("Leyendo el archivo…", "Reading the file…")
        } else if let Some(error) = &self.failure {
            return Some(language.error(error));
        } else if self.has_changes() {
            language.pick("Hay cambios sin guardar.", "There are unsaved changes.")
        } else {
            match self.done? {
                Done::Saved => language.pick("Kit guardado.", "Kit saved."),
                Done::Imported => language.pick("Kit importado.", "Kit imported."),
                Done::Exported => language.pick("Kit exportado.", "Kit exported."),
            }
        };
        Some(state.into())
    }

    fn actions(&self, language: Language) -> Element<'_, Message> {
        if self.package.is_some() {
            return Self::question(language);
        }
        let is_free = !self.busy;
        let can_save = is_free && self.has_changes();
        let can_export = is_free && !self.has_changes() && !self.saved.is_empty();
        let buttons = row![
            button(text(language.pick("Guardar", "Save")).size(13))
                .style(style::chosen)
                .on_press_maybe(can_save.then_some(Message::Save)),
            action(
                language.pick("Importar kit…", "Import kit…"),
                is_free.then_some(Message::ImportAsked)
            ),
            action(
                language.pick("Exportar kit…", "Export kit…"),
                can_export.then_some(Message::ExportAsked)
            ),
        ]
        .spacing(6)
        .align_y(Center);
        let state = self.state(language).map(|state| text(state).size(12));
        column![buttons, state].spacing(6).into()
    }

    fn colors(&self, language: Language) -> Element<'_, Message> {
        let mut list = section(language.pick("Colores", "Colors"));
        for (index, (color, typed)) in self.kit.colors.iter().zip(&self.typed).enumerate() {
            let sample = container(text(" "))
                .width(24)
                .height(24)
                .style(style::sample(color.value));
            let name = text_input(language.pick("Nombre", "Name"), &color.name)
                .on_input(move |name| Message::ColorNamed(index, name))
                .size(12);
            let code = text_input("#RRGGBB", typed)
                .on_input(move |typed| Message::ColorTyped(index, typed))
                .size(12)
                .width(90);
            list = list.push(
                row![sample, name, code, remove(Part::Color(index), language)]
                    .spacing(6)
                    .align_y(Center),
            );
        }
        list.push(action(
            language.pick("Añadir color", "Add color"),
            Some(Message::ColorAdded),
        ))
        .into()
    }

    fn fonts(&self, language: Language) -> Element<'_, Message> {
        let mut list = section(language.pick("Letras", "Fonts"));
        for (index, font) in self.kit.fonts.iter().enumerate() {
            list = list.push(entry(&font.name, None).push(remove(Part::Font(index), language)));
        }
        list.push(self.adder(
            language.pick("Añadir letra (.ttf, .otf)…", "Add font (.ttf, .otf)…"),
            Slot::Font,
        ))
        .push(note(language.pick(
            "Comprueba que la licencia de cada letra permite usarla en vídeos y compartir su archivo: es responsabilidad tuya.",
            "Check that the license of each font allows using it in videos and sharing its file: that is your responsibility.",
        )))
        .into()
    }

    fn logos(&self, language: Language) -> Element<'_, Message> {
        let mut list = section("Logos");
        for (index, logo) in self.kit.logos.iter().enumerate() {
            let part = Part::Logo(index);
            let entry = entry(&logo.name, Some(first(index, part, language)));
            list = list.push(entry.push(remove(part, language)));
        }
        list = list.push(self.adder(
            language.pick(
                "Añadir logo (PNG, JPG, WebP)…",
                "Add logo (PNG, JPG, WebP)…",
            ),
            Slot::Logo,
        ));
        if self.kit.logos.is_empty() {
            return list.into();
        }
        let corners = [
            (language.pick("Arriba izq.", "Top left"), CornerDto::TopLeft),
            (
                language.pick("Arriba der.", "Top right"),
                CornerDto::TopRight,
            ),
            (
                language.pick("Abajo izq.", "Bottom left"),
                CornerDto::BottomLeft,
            ),
            (
                language.pick("Abajo der.", "Bottom right"),
                CornerDto::BottomRight,
            ),
        ];
        let corners = corners.into_iter().fold(row![], |row, (label, corner)| {
            let is_chosen = self.kit.corner == corner;
            row.push(option(label, is_chosen, Message::CornerChosen(corner)))
        });
        list.push(choices(corners.spacing(6)))
            .push(amount(
                language.pick("Tamaño", "Size"),
                5.0..=50.0,
                self.kit.logo_size * 100.0,
                Message::LogoSized,
            ))
            .into()
    }

    fn bookend(&self, slot: Slot, language: Language) -> Element<'_, Message> {
        let (title, file, part) = if slot == Slot::Intro {
            (
                language.pick("Entrada", "Intro"),
                &self.kit.intro,
                Part::Intro,
            )
        } else {
            (
                language.pick("Cierre", "Outro"),
                &self.kit.outro,
                Part::Outro,
            )
        };
        let list = section(title);
        match file {
            Some(file) => list.push(entry(&file.name, None).push(remove(part, language))),
            None => list.push(self.adder(language.pick("Elegir vídeo…", "Choose video…"), slot)),
        }
        .into()
    }

    fn templates(&self, language: Language) -> Element<'_, Message> {
        let mut list = section(language.pick("Plantillas de texto", "Text templates"));
        for (index, template) in self.kit.templates.iter().enumerate() {
            let is_open = self.open == Some(index);
            let edit = language.pick("Editar", "Edit");
            let edit = option(edit, is_open, Message::TemplateOpened(index));
            let part = Part::Template(index);
            let entry = entry(&template.name, Some(first(index, part, language)));
            list = list.push(entry.push(edit).push(remove(part, language)));
            if is_open {
                list = list.push(self.template(index, template, language));
            }
        }
        let name = language.pick("Plantilla", "Template");
        list.push(action(
            language.pick("Añadir plantilla", "Add template"),
            Some(Message::TemplateAdded(name)),
        ))
        .into()
    }

    fn template<'a>(
        &'a self,
        index: usize,
        template: &'a BrandTemplateDto,
        language: Language,
    ) -> Element<'a, Message> {
        let current = &template.style;
        let change = move |style| Message::TemplateChanged(index, style);
        let resized = move |percent: f32| {
            change(TextStyleDto {
                size: percent / 100.0,
                ..template.style.clone()
            })
        };
        let raised = move |percent: f32| {
            change(TextStyleDto {
                caption_height: 1.0 - percent / 100.0,
                ..template.style.clone()
            })
        };
        let content = column![
            text_input(language.pick("Nombre", "Name"), &template.name)
                .on_input(move |name| Message::TemplateNamed(index, name))
                .size(12),
            colors_of(&self.kit, current, language, change),
            font_choice(&self.kit, current, language, change),
            amount(
                language.pick("Tamaño", "Size"),
                40.0..=250.0,
                current.size * 100.0,
                resized
            ),
            amount(
                language.pick("Altura subt.", "Caption height"),
                5.0..=95.0,
                (1.0 - current.caption_height) * 100.0,
                raised
            ),
            looks(index, template.captions, language),
        ]
        .spacing(8);
        container(content).padding(10).style(style::panel).into()
    }

    fn adder(&self, label: &'static str, slot: Slot) -> Element<'static, Message> {
        action(label, (!self.busy).then_some(Message::FileAsked(slot)))
    }
}

impl Slot {
    const fn kind(self) -> BrandFileKindDto {
        match self {
            Self::Font => BrandFileKindDto::Font,
            Self::Logo => BrandFileKindDto::Logo,
            Self::Intro | Self::Outro => BrandFileKindDto::Clip,
        }
    }
}

fn looks(index: usize, chosen: CaptionLook, language: Language) -> Element<'static, Message> {
    let looks = [
        (language.pick("Bloque", "Block"), CaptionLook::Block),
        ("Karaoke", CaptionLook::Karaoke),
        (
            language.pick("Palabra a palabra", "Word by word"),
            CaptionLook::Word,
        ),
    ];
    let looks = looks.into_iter().fold(row![], |row, (label, look)| {
        row.push(option(
            label,
            chosen == look,
            Message::CaptionsChosen(index, look),
        ))
    });
    choices(looks.spacing(6)).into()
}

pub(crate) fn swatches<'a, Message: Clone + 'a>(
    label: &'static str,
    kit: &BrandKitDto,
    current: [u8; 3],
    change: impl Fn([u8; 3]) -> Message,
) -> Element<'a, Message> {
    let own = kit.colors.iter().map(|color| color.value);
    let basic = BASIC_COLORS
        .into_iter()
        .filter(|basic| kit.colors.iter().all(|color| color.value != *basic));
    let colors = own.chain(basic).fold(row![], |row, color| {
        row.push(
            button(text(if color == current { "✓" } else { " " }).size(11))
                .width(24)
                .height(24)
                .padding([4, 6])
                .style(move |_, _| style::swatch(color))
                .on_press(change(color)),
        )
    });
    row![
        text(label).size(12).width(76),
        colors.spacing(4).wrap().vertical_spacing(4)
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

pub(crate) fn colors_of<'a, Message: Clone + 'a>(
    kit: &BrandKitDto,
    current: &TextStyleDto,
    language: Language,
    change: impl Fn(TextStyleDto) -> Message,
) -> Element<'a, Message> {
    let filled = |fill| {
        change(TextStyleDto {
            fill,
            ..current.clone()
        })
    };
    let marked = |accent| {
        change(TextStyleDto {
            accent,
            ..current.clone()
        })
    };
    column![
        swatches(language.pick("Color", "Color"), kit, current.fill, filled),
        swatches(
            language.pick("Destacado", "Highlight"),
            kit,
            current.accent,
            marked
        ),
    ]
    .spacing(6)
    .into()
}

pub(crate) fn font_choice<'a, Message: Clone + 'a>(
    kit: &BrandKitDto,
    current: &TextStyleDto,
    language: Language,
    change: impl Fn(TextStyleDto) -> Message,
) -> Element<'a, Message> {
    let styled = |font: Option<BrandFileDto>| {
        change(TextStyleDto {
            font,
            ..current.clone()
        })
    };
    let file = current.font.as_ref().map(|font| &font.file);
    let usual = option(
        language.pick("La del editor", "Built-in"),
        file.is_none(),
        styled(None),
    );
    let fonts = kit.fonts.iter().fold(row![usual], |row, font| {
        row.push(option(
            font.name.clone(),
            file == Some(&font.file),
            styled(Some(font.clone())),
        ))
    });
    row![
        text(language.pick("Letra", "Font")).size(12).width(76),
        fonts.spacing(4).wrap().vertical_spacing(4),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

pub(crate) fn template_choice<'a>(
    kit: &BrandKitDto,
    language: Language,
) -> Option<Element<'a, editor::Message>> {
    if kit.templates.is_empty() {
        return None;
    }
    let templates = kit.templates.iter().fold(row![], |row, template| {
        let command = TimelineCommandDto::UseTextTemplate {
            style: template.style.clone(),
            captions: template.captions,
        };
        let message = editor::Message::Edit(command);
        row.push(option(template.name.clone(), false, message))
    });
    let label = language.pick("Plantilla", "Template");
    Some(
        row![
            text(label).size(12).width(76),
            templates.spacing(4).wrap().vertical_spacing(4),
        ]
        .spacing(8)
        .align_y(Center)
        .into(),
    )
}

pub(crate) fn no_templates<'a>(language: Language) -> Element<'a, editor::Message> {
    note(language.pick(
        "Tu kit de marca no tiene plantillas. Créalas en la pantalla inicial, pestaña Marca.",
        "Your brand kit has no templates. Create them on the start screen, Brand tab.",
    ))
}

pub(crate) fn switch<'a>(
    kit: &BrandKitDto,
    timeline: Option<&TimelineDto>,
    language: Language,
) -> Element<'a, editor::Message> {
    let is_branded = timeline.is_some_and(|timeline| timeline.is_branded);
    let has_clips = timeline.is_some_and(|timeline| timeline.has_brand_clips);
    let title = language.pick("Marca", "Brand");
    let list = column![text(title).size(13).style(style::muted)].spacing(6);
    let set = |label, branded| {
        button(text(label).size(12))
            .padding([4, 10])
            .style(style::quiet)
            .on_press(editor::Message::Branded(branded))
    };
    if kit.is_empty() {
        let remove = has_clips.then(|| set(language.pick("Quitar", "Remove"), false));
        return list
            .push(remove)
            .push(note(language.pick(
                "Crea tu kit de marca en la pantalla inicial, pestaña Marca.",
                "Create your brand kit on the start screen, Brand tab.",
            )))
            .into();
    }
    let apply = language.pick("Aplicar mi marca", "Apply my brand");
    let remove = (is_branded || has_clips).then(|| set(language.pick("Quitar", "Remove"), false));
    list.push(row![set(apply, true), remove].spacing(6))
        .push(note(if is_branded {
            language.pick(
                "Los borradores de la IA llevarán tu marca: textos, logo, entrada y cierre.",
                "AI drafts will have your brand: texts, logo, intro and outro.",
            )
        } else {
            language.pick(
                "Este vídeo no usa tu marca.",
                "This video does not use your brand.",
            )
        }))
        .into()
}

pub(crate) fn missing_font<'a, Message: 'a>(
    font: &str,
    language: Language,
) -> Element<'a, Message> {
    let warning = language.pick(
        "Falta esta letra y se usa la del editor. Añádela o importa el kit que la trae:",
        "This font is missing and the built-in one is used. Add it or import the kit that has it:",
    );
    container(text(format!("{warning} {font}")).size(13).width(Fill))
        .padding([4, 10])
        .style(style::notice)
        .into()
}

fn section<'a>(title: &'static str) -> Column<'a, Message> {
    column![text(title).size(13).style(style::muted)].spacing(6)
}

fn note<'a, Message: 'a>(content: &'static str) -> Element<'a, Message> {
    text(content)
        .size(11)
        .style(style::muted)
        .width(Fill)
        .into()
}

fn action(label: &'static str, message: Option<Message>) -> Element<'static, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::quiet)
        .on_press_maybe(message)
        .into()
}

fn option<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    active: bool,
    message: Message,
) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

fn entry<'a>(name: &'a str, mark: Option<Element<'a, Message>>) -> Row<'a, Message> {
    row![text(name).size(12).width(Fill), mark]
        .spacing(6)
        .align_y(Center)
}

fn first(index: usize, part: Part, language: Language) -> Element<'static, Message> {
    let label = if index == 0 {
        language.pick("Principal", "Main")
    } else {
        language.pick("Hacer principal", "Make main")
    };
    option(label, index == 0, Message::MadeFirst(part))
}

fn remove(part: Part, language: Language) -> Element<'static, Message> {
    action(
        language.pick("Quitar", "Remove"),
        Some(Message::Removed(part)),
    )
}

fn amount<'a>(
    label: &'static str,
    range: std::ops::RangeInclusive<f32>,
    percent: f32,
    change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(label).size(12).width(76),
        slider(range, percent, change).step(1.0_f32),
        text(format!("{percent:.0} %")).size(12).width(44),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

async fn choose_file(slot: Slot) -> Option<PathBuf> {
    let (name, extensions): (&str, &[&str]) = match slot {
        Slot::Font => ("Letra", &["ttf", "otf"]),
        Slot::Logo => ("Logo", &["png", "jpg", "jpeg", "webp"]),
        Slot::Intro | Slot::Outro => ("Vídeo", &["mp4", "mov", "m4v", "mkv", "webm"]),
    };
    let dialog = rfd::AsyncFileDialog::new().add_filter(name, extensions);
    Some(dialog.pick_file().await?.path().to_owned())
}

async fn choose_package() -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new().add_filter("Kit de marca", &[BRAND_EXTENSION]);
    Some(dialog.pick_file().await?.path().to_owned())
}

async fn choose_destination() -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new()
        .add_filter("Kit de marca", &[BRAND_EXTENSION])
        .set_file_name(format!("marca.{BRAND_EXTENSION}"));
    let file = dialog.save_file().await?;
    Some(file.path().with_extension(BRAND_EXTENSION))
}

#[cfg(test)]
mod tests;
