use super::{Inspected, Message, Property, control, heading, titled};
use crate::brand;
use crate::focus::{button, choices};
use crate::style;
use crate::texts::Language;
use contracts::{
    ClipKind, CountDto, GraphicDto, MotionDto, MotionKindDto, ShapeDto, ShapeKindDto,
    ShapeOutlineDto, TextAlignDto, TextBoxDto, TextShadowDto, TextStyleDto, TimelineCommandDto,
};
use iced::keyboard::Key;
use iced::keyboard::key::Named;
use iced::widget::text_editor::{self, Binding};
use iced::widget::{Column, column, row, text};
use iced::{Element, Fill};

const LARGEST_COUNT: f32 = 100.0;
const LONGEST_LINE: f32 = 60.0;
const SHORTEST_LINE: u8 = 8;
const NEW_LINE_LETTERS: u8 = 30;
const SHAPE_OUTLINE: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Amount {
    LetterSpacing,
    LineSpacing,
    RestSize,
    Outline,
    ShadowOpacity,
    ShadowDistance,
    ShadowBlur,
    ShadowAngle,
    BoxOpacity,
    BoxPadding,
    BoxRoundness,
    LineLetters,
    CaptionLines,
    Entrance,
    Exit,
    CountFrom,
    CountTo,
    ShapeWidth,
    ShapeHeight,
    ShapeRoundness,
    ShapeOutline,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "every slider has a small range"
)]
const fn whole(value: f32) -> u8 {
    value.round() as u8
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "every slider has a small range"
)]
const fn count(value: f32) -> i32 {
    value.round() as i32
}

#[expect(
    clippy::float_cmp,
    reason = "an untouched value is exactly the starting one"
)]
pub(super) fn is_in_use(style: &TextStyleDto, option: &str) -> Option<bool> {
    let usual = TextStyleDto::default();
    Some(match option {
        "title.outline" => {
            (style.outline, style.outline_width) != (usual.outline, usual.outline_width)
        }
        "title.shadow" => style.shadow.is_some(),
        "title.background" => style.background.is_some(),
        "title.layout" => {
            style.align != usual.align
                || [style.letter_spacing, style.line_spacing, style.rest_size]
                    != [usual.letter_spacing, usual.line_spacing, usual.rest_size]
        }
        "title.caption-limits" => style.line_letters.is_some(),
        _ => return None,
    })
}

const fn motion_name(kind: MotionKindDto, language: Language) -> &'static str {
    match kind {
        MotionKindDto::Fade => language.pick("Fundido", "Fade"),
        MotionKindDto::SlideLeft => language.pick("Hacia la izquierda", "To the left"),
        MotionKindDto::SlideRight => language.pick("Hacia la derecha", "To the right"),
        MotionKindDto::SlideUp => language.pick("Hacia arriba", "Upwards"),
        MotionKindDto::SlideDown => language.pick("Hacia abajo", "Downwards"),
        MotionKindDto::Typewriter => language.pick("Máquina de escribir", "Typewriter"),
        MotionKindDto::WordByWord => language.pick("Por palabras", "By words"),
        MotionKindDto::Pop => language.pick("Rebote", "Pop"),
        MotionKindDto::Zoom => language.pick("Acercar", "Zoom"),
    }
}

pub(crate) const fn shape_name(kind: ShapeKindDto, language: Language) -> &'static str {
    match kind {
        ShapeKindDto::Rectangle => language.pick("Rectángulo", "Rectangle"),
        ShapeKindDto::Ellipse => language.pick("Elipse", "Ellipse"),
        ShapeKindDto::Line => language.pick("Línea", "Line"),
        ShapeKindDto::Arrow => language.pick("Flecha", "Arrow"),
    }
}

fn choice<'a>(label: &'static str, active: bool, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

fn note<'a>(content: &'static str) -> Element<'a, Message> {
    text(content)
        .size(11)
        .style(style::muted)
        .width(Fill)
        .into()
}

impl Inspected {
    pub(super) const fn has_own_design(&self) -> bool {
        self.graphic.design.is_some()
    }

    pub(super) fn restyled(&self, style: TextStyleDto) -> TimelineCommandDto {
        if self.has_own_design() {
            self.drawn(GraphicDto {
                design: Some(Box::new(style)),
                ..self.graphic.clone()
            })
        } else {
            TimelineCommandDto::SetTextStyle { style }
        }
    }

    const fn drawn(&self, graphic: GraphicDto) -> TimelineCommandDto {
        TimelineCommandDto::SetGraphic {
            clip: self.clip,
            graphic,
        }
    }

    const fn is_caption(&self) -> bool {
        matches!(self.source.kind, ClipKind::Caption { .. })
    }

    fn moved(&self, entrance: Option<MotionDto>, exit: Option<MotionDto>) -> TimelineCommandDto {
        TimelineCommandDto::SetMotion {
            clip: self.clip,
            entrance,
            exit,
            whole_track: self.is_caption(),
        }
    }

    pub(super) fn set_amount(&mut self, amount: Amount, value: f32) {
        let percent = value / 100.0;
        let style = &mut self.text_style;
        let ticks = crate::timeline::ticks(value);
        match amount {
            Amount::LetterSpacing => style.letter_spacing = percent,
            Amount::LineSpacing => style.line_spacing = percent,
            Amount::RestSize => style.rest_size = percent,
            Amount::Outline => style.outline_width = percent,
            Amount::ShadowOpacity => self.change_shadow(|shadow| shadow.opacity = percent),
            Amount::ShadowDistance => self.change_shadow(|shadow| shadow.distance = percent),
            Amount::ShadowBlur => self.change_shadow(|shadow| shadow.blur = percent),
            Amount::ShadowAngle => self.change_shadow(|shadow| shadow.angle = value),
            Amount::BoxOpacity => self.change_box(|own| own.opacity = percent),
            Amount::BoxPadding => self.change_box(|own| own.padding = percent),
            Amount::BoxRoundness => self.change_box(|own| own.roundness = percent),
            Amount::LineLetters => {
                let letters = whole(value);
                style.line_letters = (letters >= SHORTEST_LINE).then_some(letters);
            }
            Amount::CaptionLines => style.caption_lines = whole(value),
            Amount::Entrance => {
                if let Some(motion) = &mut self.graphic.entrance {
                    motion.duration_ticks = ticks;
                }
            }
            Amount::Exit => {
                if let Some(motion) = &mut self.graphic.exit {
                    motion.duration_ticks = ticks;
                }
            }
            Amount::CountFrom => self.change_count(|own| own.from = count(value)),
            Amount::CountTo => self.change_count(|own| own.to = count(value)),
            Amount::ShapeWidth => self.change_shape(|shape| shape.width = percent),
            Amount::ShapeHeight => self.change_shape(|shape| shape.height = percent),
            Amount::ShapeRoundness => self.change_shape(|shape| shape.roundness = percent),
            Amount::ShapeOutline => self.change_shape(|shape| {
                if let Some(outline) = &mut shape.outline {
                    outline.width = percent;
                }
            }),
        }
    }

    fn change_shadow(&mut self, change: impl FnOnce(&mut TextShadowDto)) {
        self.text_style.shadow.as_mut().map(change);
    }

    fn change_box(&mut self, change: impl FnOnce(&mut TextBoxDto)) {
        self.text_style.background.as_mut().map(change);
    }

    fn change_count(&mut self, change: impl FnOnce(&mut CountDto)) {
        self.graphic.count.as_mut().map(change);
    }

    fn change_shape(&mut self, change: impl FnOnce(&mut ShapeDto)) {
        if let ClipKind::Shape { shape } = &mut self.source.kind {
            change(shape);
        }
    }

    pub(super) fn amount_command(&self, amount: Amount) -> Option<TimelineCommandDto> {
        Some(match amount {
            Amount::LetterSpacing
            | Amount::LineSpacing
            | Amount::RestSize
            | Amount::Outline
            | Amount::ShadowOpacity
            | Amount::ShadowDistance
            | Amount::ShadowBlur
            | Amount::ShadowAngle
            | Amount::BoxOpacity
            | Amount::BoxPadding
            | Amount::BoxRoundness => self.restyled(self.text_style.clone()),
            Amount::LineLetters | Amount::CaptionLines => TimelineCommandDto::FitCaptions {
                line_letters: self.text_style.line_letters,
                lines: self.text_style.caption_lines,
            },
            Amount::Entrance | Amount::Exit => self.moved(self.graphic.entrance, self.graphic.exit),
            Amount::CountFrom | Amount::CountTo => self.drawn(self.graphic.clone()),
            Amount::ShapeWidth
            | Amount::ShapeHeight
            | Amount::ShapeRoundness
            | Amount::ShapeOutline => self.shaped(self.shape()?),
        })
    }

    const fn shape(&self) -> Option<ShapeDto> {
        match self.source.kind {
            ClipKind::Shape { shape } => Some(shape),
            _ => None,
        }
    }

    const fn shaped(&self, shape: ShapeDto) -> TimelineCommandDto {
        TimelineCommandDto::SetShape {
            clip: self.clip,
            shape,
        }
    }

    pub(crate) fn write(&mut self, action: text_editor::Action) {
        if let Some(writing) = &mut self.writing {
            writing.perform(action);
            let content = writing.text();
            self.text = Some(content.trim_end_matches('\n').into());
        }
    }

    pub(super) fn writer(&self, language: Language) -> Option<Element<'_, Message>> {
        let writing = self.writing.as_ref()?;
        let editor = iced::widget::text_editor(writing)
            .on_action(Message::TextEdited)
            .key_binding(|press| match press.key {
                Key::Named(Named::Enter) if !press.modifiers.shift() => {
                    Some(Binding::Custom(Message::TextAccepted))
                }
                Key::Named(Named::Enter) => Some(Binding::Enter),
                _ => Binding::from_key_press(press),
            })
            .height(iced::Shrink)
            .size(14);
        let ClipKind::Title { text: saved } = &self.source.kind else {
            return None;
        };
        let has_changed = self.text.as_ref().is_some_and(|own| own != saved);
        let hint = language.pick(
            "Intro guarda. Mayús + Intro añade una línea. Con Win + punto eliges un emoji.",
            "Enter saves. Shift + Enter adds a line. Win + period opens the emojis.",
        );
        let save = has_changed.then(|| {
            let label = language.pick("Guardar el texto", "Save the text");
            choice(label, true, Message::TextAccepted)
        });
        Some(column![editor, note(hint), save].spacing(6).into())
    }

    pub(super) fn whose_design(&self, language: Language) -> Element<'_, Message> {
        let own = self.has_own_design();
        let with = |design| {
            Message::Edit(self.drawn(GraphicDto {
                design,
                ..self.graphic.clone()
            }))
        };
        let buttons = row![
            choice(
                language.pick("El del vídeo", "Of the video"),
                !own,
                with(None)
            ),
            choice(
                language.pick("Propio", "Its own"),
                own,
                with(Some(Box::new(self.text_style.clone())))
            ),
        ];
        column![
            heading(language.pick("Diseño de este texto", "Design of this text")),
            choices(buttons.spacing(6)),
        ]
        .spacing(6)
        .into()
    }

    pub(super) fn details(&self, language: Language) -> Vec<Element<'_, Message>> {
        let mut content = Vec::new();
        if self.has("title.outline") {
            content.extend(self.outline(language));
        }
        if self.has("title.background") {
            content.extend(self.background(language));
        }
        if self.has("title.shadow") {
            content.extend(self.shadow(language));
        }
        if self.has("title.layout") {
            content.extend(self.layout(language));
        }
        content
    }

    fn colored(
        &self,
        label: &'static str,
        current: [u8; 3],
        change: impl Fn(&mut TextStyleDto, [u8; 3]),
    ) -> Element<'_, Message> {
        brand::swatches(label, &self.kit, current, |color| {
            let mut style = self.text_style.clone();
            change(&mut style, color);
            Message::Edit(self.restyled(style))
        })
    }

    fn switched(
        &self,
        label: &'static str,
        active: bool,
        change: impl FnOnce(&mut TextStyleDto),
    ) -> Element<'_, Message> {
        let mut style = self.text_style.clone();
        change(&mut style);
        choice(label, active, Message::Edit(self.restyled(style)))
    }

    fn outline(&self, language: Language) -> Vec<Element<'_, Message>> {
        let style = &self.text_style;
        vec![
            self.colored(
                language.pick("Contorno", "Outline"),
                style.outline,
                |style, color| style.outline = color,
            ),
            control(
                language.pick("Grosor", "Width"),
                Property::Drawn(Amount::Outline),
                0.0..=30.0,
                style.outline_width * 100.0,
                1.0,
            ),
        ]
    }

    fn background(&self, language: Language) -> Vec<Element<'_, Message>> {
        let own = self.text_style.background;
        let toggled = own.is_none().then_some(TextBoxDto::USUAL);
        let label = language.pick("Fondo detrás del texto", "Box behind the text");
        let mut content =
            vec![self.switched(label, own.is_some(), |style| style.background = toggled)];
        let Some(own) = own else {
            return content;
        };
        content.push(self.colored(
            language.pick("Color fondo", "Box color"),
            own.color,
            |style, color| {
                style.background = Some(TextBoxDto { color, ..own });
            },
        ));
        let rows = [
            (
                language.pick("Opacidad", "Opacity"),
                Amount::BoxOpacity,
                100.0,
                own.opacity,
            ),
            (
                language.pick("Margen", "Padding"),
                Amount::BoxPadding,
                200.0,
                own.padding,
            ),
            (
                language.pick("Esquinas", "Corners"),
                Amount::BoxRoundness,
                100.0,
                own.roundness,
            ),
        ];
        content
            .extend(rows.map(|(label, amount, most, value)| percent(label, amount, most, value)));
        content
    }

    fn shadow(&self, language: Language) -> Vec<Element<'_, Message>> {
        let own = self.text_style.shadow;
        let toggled = own.is_none().then_some(TextShadowDto::USUAL);
        let label = language.pick("Sombra", "Shadow");
        let mut content = vec![self.switched(label, own.is_some(), |style| style.shadow = toggled)];
        let Some(own) = own else {
            return content;
        };
        content.push(self.colored(
            language.pick("Color sombra", "Shadow color"),
            own.color,
            |style, color| {
                style.shadow = Some(TextShadowDto { color, ..own });
            },
        ));
        let rows = [
            (
                language.pick("Opacidad", "Opacity"),
                Amount::ShadowOpacity,
                own.opacity,
            ),
            (
                language.pick("Distancia", "Distance"),
                Amount::ShadowDistance,
                own.distance,
            ),
            (
                language.pick("Desenfoque", "Blur"),
                Amount::ShadowBlur,
                own.blur,
            ),
        ];
        content.extend(rows.map(|(label, amount, value)| percent(label, amount, 100.0, value)));
        content.push(control(
            language.pick("Ángulo", "Angle"),
            Property::Drawn(Amount::ShadowAngle),
            -180.0..=180.0,
            own.angle,
            5.0,
        ));
        content
    }

    fn layout(&self, language: Language) -> Vec<Element<'_, Message>> {
        let style = &self.text_style;
        let aligned = [
            (language.pick("Izquierda", "Left"), TextAlignDto::Left),
            (language.pick("Centro", "Center"), TextAlignDto::Center),
            (language.pick("Derecha", "Right"), TextAlignDto::Right),
        ];
        let buttons = aligned.into_iter().fold(row![], |row, (label, align)| {
            row.push(self.switched(label, style.align == align, |style| style.align = align))
        });
        vec![
            choices(buttons.spacing(6)).into(),
            control(
                language.pick("Entre letras", "Letter gap"),
                Property::Drawn(Amount::LetterSpacing),
                -10.0..=100.0,
                style.letter_spacing * 100.0,
                1.0,
            ),
            control(
                language.pick("Entre líneas", "Line gap"),
                Property::Drawn(Amount::LineSpacing),
                60.0..=300.0,
                style.line_spacing * 100.0,
                5.0,
            ),
            control(
                language.pick("Tamaño 2.ª línea", "2nd line size"),
                Property::Drawn(Amount::RestSize),
                20.0..=200.0,
                style.rest_size * 100.0,
                5.0,
            ),
        ]
    }

    pub(super) fn motions(&self, language: Language) -> Vec<Element<'_, Message>> {
        if !self.has("title.motion") {
            return Vec::new();
        }
        let has_text = self.text.is_some();
        let (entrance, exit) = (self.graphic.entrance, self.graphic.exit);
        let row_of = |current: Option<MotionDto>, change: &dyn Fn(Option<MotionDto>) -> Message| {
            let none = choice(
                language.pick("Ninguna", "None"),
                current.is_none(),
                change(None),
            );
            let kinds = MotionKindDto::ALL
                .into_iter()
                .filter(|kind| has_text || !kind.needs_text());
            let buttons = kinds.fold(row![none], |row, kind| {
                let motion = MotionDto {
                    kind,
                    duration_ticks: current
                        .map_or_else(|| kind.usual_ticks(), |motion| motion.duration_ticks),
                };
                let active = current.is_some_and(|motion| motion.kind == kind);
                row.push(choice(
                    motion_name(kind, language),
                    active,
                    change(Some(motion)),
                ))
            });
            choices(buttons.spacing(4).wrap().vertical_spacing(4))
        };
        let lasting = |amount, motion: Option<MotionDto>| {
            motion.map(|motion| {
                control(
                    language.pick("Segundos", "Seconds"),
                    Property::Drawn(amount),
                    0.1..=5.0,
                    crate::timeline::seconds(motion.duration_ticks),
                    0.1,
                )
            })
        };
        let titles = if self.is_caption() {
            (
                language.pick(
                    "Entrada de todos los subtítulos",
                    "Entrance of every caption",
                ),
                language.pick("Salida de todos los subtítulos", "Exit of every caption"),
            )
        } else {
            (
                language.pick("Entrada animada", "Animated entrance"),
                language.pick("Salida animada", "Animated exit"),
            )
        };
        let enter = |motion| Message::Edit(self.moved(motion, exit));
        let leave = |motion| Message::Edit(self.moved(entrance, motion));
        [
            Some(heading(titles.0)),
            Some(row_of(entrance, &enter).into()),
            lasting(Amount::Entrance, entrance),
            Some(heading(titles.1)),
            Some(row_of(exit, &leave).into()),
            lasting(Amount::Exit, exit),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub(super) fn running(&self, language: Language) -> Vec<Element<'_, Message>> {
        let mut content = Vec::new();
        if !matches!(self.source.kind, ClipKind::Title { .. }) {
            return content;
        }
        if self.has("title.credits") {
            let rolls = GraphicDto {
                rolls: !self.graphic.rolls,
                ..self.graphic.clone()
            };
            content.push(choice(
                language.pick("Subir como créditos", "Roll like credits"),
                self.graphic.rolls,
                Message::Edit(self.drawn(rolls)),
            ));
        }
        if self.has("title.counter") {
            content.extend(self.counter(language));
        }
        content
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "counts are limited to one million"
    )]
    fn counter(&self, language: Language) -> Vec<Element<'_, Message>> {
        let own = self.graphic.count;
        let with = |count| {
            Message::Edit(self.drawn(GraphicDto {
                count,
                ..self.graphic.clone()
            }))
        };
        let usual = CountDto {
            from: 10,
            to: 0,
            clock: false,
        };
        let label = language.pick("Número que cambia solo", "Number that changes by itself");
        let toggled = own.is_none().then_some(usual);
        let mut content = vec![choice(label, own.is_some(), with(toggled))];
        let Some(own) = own else {
            return content;
        };
        let largest = [own.from, own.to]
            .map(|value| value.unsigned_abs() as f32)
            .into_iter()
            .fold(LARGEST_COUNT, f32::max);
        let clock = CountDto {
            clock: !own.clock,
            ..own
        };
        content.extend([
            control(
                language.pick("Desde", "From"),
                Property::Drawn(Amount::CountFrom),
                0.0..=largest * 2.0,
                own.from as f32,
                1.0,
            ),
            control(
                language.pick("Hasta", "To"),
                Property::Drawn(Amount::CountTo),
                0.0..=largest * 2.0,
                own.to as f32,
                1.0,
            ),
            choice(
                language.pick("Como un reloj (1:05)", "Like a clock (1:05)"),
                own.clock,
                with(Some(clock)),
            ),
            note(language.pick(
                "En el texto, {} marca el sitio del número. Todos duran lo mismo en pantalla.",
                "In the text, {} marks the place of the number. Each one stays the same time.",
            )),
        ]);
        content
    }

    pub(super) fn caption_limits(&self, language: Language) -> Vec<Element<'_, Message>> {
        if !self.is_caption() || !self.has("title.caption-limits") {
            return Vec::new();
        }
        let style = &self.text_style;
        let limited = style.line_letters.is_some();
        let toggled = TimelineCommandDto::FitCaptions {
            line_letters: (!limited).then_some(NEW_LINE_LETTERS),
            lines: style.caption_lines,
        };
        let label = language.pick("Limitar las letras por línea", "Limit the letters per line");
        let mut content = vec![choice(label, limited, Message::Edit(toggled))];
        if let Some(letters) = style.line_letters {
            content.extend([
                control(
                    language.pick("Letras/línea", "Letters/line"),
                    Property::Drawn(Amount::LineLetters),
                    f32::from(SHORTEST_LINE)..=LONGEST_LINE,
                    f32::from(letters),
                    1.0,
                ),
                control(
                    language.pick("Líneas", "Lines"),
                    Property::Drawn(Amount::CaptionLines),
                    1.0..=6.0,
                    f32::from(style.caption_lines),
                    1.0,
                ),
                note(language.pick(
                    "Los subtítulos más largos se reparten en varios.",
                    "Longer captions are divided into several.",
                )),
            ]);
        }
        titled(
            language.pick("Tamaño de todos los subtítulos", "Length of every caption"),
            content,
        )
    }

    pub(super) fn figure(&self, language: Language) -> Option<Element<'_, Message>> {
        let shape = self.shape().filter(|_| self.has("title.shape"))?;
        let set = |shape| Message::Edit(self.shaped(shape));
        let kinds = [
            ShapeKindDto::Rectangle,
            ShapeKindDto::Ellipse,
            ShapeKindDto::Line,
            ShapeKindDto::Arrow,
        ];
        let kinds = kinds.into_iter().fold(row![], |row, kind| {
            row.push(choice(
                shape_name(kind, language),
                shape.kind == kind,
                set(ShapeDto { kind, ..shape }),
            ))
        });
        let filled = ShapeDto {
            fill: shape.fill.is_none().then_some(ShapeDto::FILL),
            ..shape
        };
        let outlined = ShapeDto {
            outline: shape.outline.is_none().then_some(ShapeOutlineDto {
                color: [255; 3],
                width: SHAPE_OUTLINE,
            }),
            ..shape
        };
        let filling = ShapeDto {
            fills_up: !shape.fills_up,
            ..shape
        };
        let is_round = matches!(shape.kind, ShapeKindDto::Rectangle | ShapeKindDto::Line);
        let mut content: Column<'_, Message> = column![
            heading(language.pick("Forma", "Shape")),
            choices(kinds.spacing(4).wrap().vertical_spacing(4)),
            percent(
                language.pick("Ancho", "Width"),
                Amount::ShapeWidth,
                200.0,
                shape.width
            ),
            percent(
                language.pick("Alto", "Height"),
                Amount::ShapeHeight,
                200.0,
                shape.height
            ),
        ]
        .spacing(6);
        if is_round {
            content = content.push(percent(
                language.pick("Esquinas", "Corners"),
                Amount::ShapeRoundness,
                100.0,
                shape.roundness,
            ));
        }
        content = content.push(choice(
            language.pick("Relleno", "Fill"),
            shape.fill.is_some(),
            set(filled),
        ));
        if let Some(fill) = shape.fill {
            let label = language.pick("Color", "Color");
            content = content.push(brand::swatches(label, &self.kit, fill, |color| {
                let fill = Some(color);
                set(ShapeDto { fill, ..shape })
            }));
        }
        content = content.push(choice(
            language.pick("Contorno", "Outline"),
            shape.outline.is_some(),
            set(outlined),
        ));
        if let Some(outline) = shape.outline {
            let label = language.pick("Color cont.", "Outline color");
            let recolored = |color| {
                let outline = Some(ShapeOutlineDto { color, ..outline });
                set(ShapeDto { outline, ..shape })
            };
            content = content
                .push(brand::swatches(label, &self.kit, outline.color, recolored))
                .push(control(
                    language.pick("Grosor", "Width"),
                    Property::Drawn(Amount::ShapeOutline),
                    0.0..=20.0,
                    outline.width * 100.0,
                    0.5,
                ));
        }
        let label = language.pick("Llenarse mientras dura el clip", "Fill up along the clip");
        Some(
            content
                .push(choice(label, shape.fills_up, set(filling)))
                .into(),
        )
    }
}

fn percent<'a>(label: &'static str, amount: Amount, most: f32, value: f32) -> Element<'a, Message> {
    let is_size = matches!(amount, Amount::ShapeWidth | Amount::ShapeHeight);
    let (least, step) = if is_size { (0.5, 0.5) } else { (0.0, 1.0) };
    control(
        label,
        Property::Drawn(amount),
        least..=most,
        value * 100.0,
        step,
    )
}

pub(super) fn writing(kind: &ClipKind) -> Option<text_editor::Content> {
    match kind {
        ClipKind::Title { text } => Some(text_editor::Content::with_text(text)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
