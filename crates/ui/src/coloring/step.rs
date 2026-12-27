use super::{Coloring, Message, View, hint, lines, list, said, section, send, small};
use crate::editor;
use crate::focus::{button, slider};
use crate::grading;
use crate::style;
use crate::texts::Language;
use contracts::{ClipDto, ClipKind, ColorLineDto, ColorStepDto, MaskDto, MaskShapeDto, ToneDto};
use iced::widget::{column, row, text, text_input};
use iced::{Center, Fill};
use std::ops::RangeInclusive;

type Part = fn(&mut ColorStepDto) -> &mut f32;
type Tint = fn(&mut ColorStepDto) -> &mut [f32; 3];

fn own(step: &mut ColorStepDto) -> &mut MaskDto {
    step.mask.get_or_insert(MaskDto::new(MaskShapeDto::Ellipse))
}

struct Edited<'a> {
    steps: &'a [ColorStepDto],
    index: usize,
}

impl Edited<'_> {
    fn step(&self) -> &ColorStepDto {
        &self.steps[self.index]
    }

    fn with(&self, change: impl FnOnce(&mut ColorStepDto)) -> Vec<ColorStepDto> {
        let mut steps = self.steps.to_vec();
        change(&mut steps[self.index]);
        steps
    }

    fn chosen(&self, change: impl FnOnce(&mut ColorStepDto)) -> Message {
        Message::Chosen(self.with(change))
    }

    fn level<'v>(
        &self,
        label: &'static str,
        range: RangeInclusive<f32>,
        unit: f32,
        part: Part,
    ) -> View<'v> {
        let (steps, index) = (self.steps.to_vec(), self.index);
        let value = *part(&mut self.step().clone()) * unit;
        let moved = move |value: f32| {
            let mut steps = steps.clone();
            *part(&mut steps[index]) = value / unit;
            send(Message::Moved(steps))
        };
        let (step, shown) = if unit > 1.0 {
            (1.0, format!("{value:.0}"))
        } else if *range.end() > 10.0 {
            (1.0, format!("{value:.0}°"))
        } else {
            (0.05, format!("{value:.2}"))
        };
        row![
            text(label).size(12).width(76),
            slider(range, value, moved)
                .step(step)
                .on_release(send(Message::Settled)),
            text(shown).size(12).width(44),
        ]
        .spacing(8)
        .align_y(Center)
        .into()
    }

    fn basics<'v>(&self, language: Language) -> Vec<View<'v>> {
        let pick = |spanish, english| language.pick(spanish, english);
        vec![
            self.level(pick("Exposición", "Exposure"), -3.0..=3.0, 1.0, |own| {
                &mut own.exposure
            }),
            self.level(pick("Contraste", "Contrast"), 0.0..=200.0, 100.0, |own| {
                &mut own.contrast
            }),
            self.level(
                pick("Saturación", "Saturation"),
                0.0..=200.0,
                100.0,
                |own| &mut own.saturation,
            ),
            self.level(
                pick("Temperatura", "Temperature"),
                -50.0..=50.0,
                100.0,
                |own| &mut own.temperature,
            ),
            self.level(
                pick("Verde-magenta", "Green-magenta"),
                -50.0..=50.0,
                100.0,
                |own| &mut own.tint,
            ),
            self.level(pick("Sombras", "Shadows"), -200.0..=200.0, 100.0, |own| {
                &mut own.shadows
            }),
            self.level(pick("Luces", "Highlights"), -200.0..=200.0, 100.0, |own| {
                &mut own.highlights
            }),
            self.wheels(language),
        ]
    }

    fn wheels<'v>(&self, language: Language) -> View<'v> {
        let wheel = |label, tint: Tint| {
            let (steps, index) = (self.steps.to_vec(), self.index);
            let current = *tint(&mut self.step().clone());
            let changed = move |value, is_final: bool| {
                let mut steps = steps.clone();
                *tint(&mut steps[index]) = value;
                let message = if is_final {
                    Message::Chosen
                } else {
                    Message::Moved
                };
                send(message(steps))
            };
            let wheel = grading::tint_wheel(current, changed, send(Message::Settled));
            column![wheel, text(label).size(11)]
                .spacing(4)
                .align_x(Center)
        };
        row![
            wheel(language.pick("Sombras", "Shadows"), |own| &mut own
                .shadow_tint),
            wheel(language.pick("Medios", "Midtones"), |own| &mut own
                .midtone_tint),
            wheel(language.pick("Luces", "Highlights"), |own| &mut own
                .highlight_tint),
        ]
        .spacing(8)
        .into()
    }

    fn drawn<'v>(
        &self,
        known: [ColorLineDto; 4],
        current: ColorLineDto,
        language: Language,
    ) -> Vec<View<'v>> {
        let names = known.into_iter().map(|line| {
            let is_used = !self.step().curves.line(line).is_empty();
            let mark = if is_used { " •" } else { "" };
            let label = format!("{}{mark}", said(line.name(), language));
            small(label, line == current, Some(Message::Line(line)))
        });
        let (steps, index) = (self.steps.to_vec(), self.index);
        let changed = move |points: Vec<[f32; 2]>, is_final: bool| {
            let mut steps = steps.clone();
            *steps[index].curves.line_mut(current) = points;
            let message = if is_final {
                Message::Chosen
            } else {
                Message::Moved
            };
            send(message(steps))
        };
        let points = self.step().curves.line(current).to_vec();
        vec![
            list(names),
            lines::editor(current, points, changed, send(Message::Settled), language),
        ]
    }

    fn picker<'v>(&self, own: &Coloring, language: Language) -> Vec<View<'v>> {
        let step = self.step();
        let (id, tone) = (step.id, step.tone);
        let pick = |spanish, english| language.pick(spanish, english);
        let starts = [
            (pick("Todo", "Everything"), None),
            (pick("Piel", "Skin"), Some(ToneDto::SKIN)),
            (pick("Cielo", "Sky"), Some(ToneDto::SKY)),
        ];
        let starts = starts.into_iter().map(|(label, start)| {
            small(
                label,
                tone == start,
                Some(self.chosen(|step| step.tone = start)),
            )
        });
        let is_picking = own.picking == Some(id);
        let picking = Message::Picking((!is_picking).then_some(id));
        let label = pick("Cuentagotas", "Eyedropper");
        let mut content = vec![list(starts.chain([small(
            label,
            is_picking,
            Some(picking),
        )]))];
        if is_picking {
            content.push(hint(pick(
                "Haz clic en el color dentro del visor, o mueve la mira con las flechas y pulsa Intro.",
                "Click the color in the viewer, or move the target with the arrows and press Enter.",
            )));
        }
        let Some(tone) = tone else {
            return content;
        };
        content.extend([
            self.level(pick("Tono", "Hue"), 0.0..=360.0, 1.0, |own| {
                &mut own.tone.get_or_insert_default().hue
            }),
            self.level(pick("Anchura", "Width"), 5.0..=360.0, 1.0, |own| {
                &mut own.tone.get_or_insert_default().width
            }),
            self.level(
                pick("Satur. desde", "Satur. from"),
                0.0..=100.0,
                100.0,
                |own| &mut own.tone.get_or_insert_default().saturation[0],
            ),
            self.level(
                pick("Satur. hasta", "Satur. to"),
                0.0..=100.0,
                100.0,
                |own| &mut own.tone.get_or_insert_default().saturation[1],
            ),
            self.level(pick("Luz desde", "Light from"), 0.0..=100.0, 100.0, |own| {
                &mut own.tone.get_or_insert_default().light[0]
            }),
            self.level(pick("Luz hasta", "Light to"), 0.0..=100.0, 100.0, |own| {
                &mut own.tone.get_or_insert_default().light[1]
            }),
            self.level(pick("Suavidad", "Softness"), 0.0..=100.0, 100.0, |own| {
                &mut own.tone.get_or_insert_default().softness
            }),
        ]);
        let inverted = ToneDto {
            inverted: !tone.inverted,
            ..tone
        };
        let is_shown = own.shown == Some(id);
        content.push(list([
            small(
                pick("Cambiar todo lo demás", "Change all the rest"),
                tone.inverted,
                Some(self.chosen(|step| step.tone = Some(inverted))),
            ),
            small(
                pick("Ver la selección", "Show the selection"),
                is_shown,
                Some(Message::Shown((!is_shown).then_some(id))),
            ),
        ]));
        content
    }

    fn mask<'v>(&self, follows: bool, language: Language) -> Vec<View<'v>> {
        let step = self.step();
        let pick = |spanish, english| language.pick(spanish, english);
        let shapes = [
            (pick("No", "No"), None),
            (
                pick("Rectángulo", "Rectangle"),
                Some(MaskShapeDto::Rectangle),
            ),
            (pick("Elipse", "Ellipse"), Some(MaskShapeDto::Ellipse)),
        ];
        let shapes = shapes.into_iter().map(|(label, shape)| {
            let next = shape.map(|shape| MaskDto {
                shape,
                ..step.mask.unwrap_or(MaskDto::new(shape))
            });
            let is_on = step.mask.map(|mask| mask.shape) == shape;
            small(label, is_on, Some(self.chosen(|step| step.mask = next)))
        });
        let mut content = vec![list(shapes)];
        if follows {
            let label = pick("Seguir la cara", "Follow the face");
            content.push(small(label, step.follows, Some(Message::Follow(step.id))));
        }
        let Some(mask) = step.mask else {
            return content;
        };
        if !step.follows {
            content.extend([
                self.level(pick("Centro X", "Center X"), 0.0..=100.0, 100.0, |step| {
                    &mut own(step).x
                }),
                self.level(pick("Centro Y", "Center Y"), 0.0..=100.0, 100.0, |step| {
                    &mut own(step).y
                }),
                self.level(pick("Ancho", "Width"), 1.0..=200.0, 100.0, |step| {
                    &mut own(step).width
                }),
                self.level(pick("Alto", "Height"), 1.0..=200.0, 100.0, |step| {
                    &mut own(step).height
                }),
            ]);
        }
        content.push(
            self.level(pick("Suavidad", "Feather"), 0.0..=100.0, 100.0, |step| {
                &mut own(step).feather
            }),
        );
        content.push(small(
            pick("Invertir", "Invert"),
            mask.inverted,
            Some(self.chosen(|step| own(step).inverted = !mask.inverted)),
        ));
        content
    }
}

fn title(step: &ColorStepDto, number: usize, language: Language) -> String {
    let label = match &*step.name {
        "" => format!("{} {number}", language.pick("Paso", "Step")),
        ColorStepDto::BALANCE => language
            .pick("Equilibrio automático", "Automatic balance")
            .into(),
        ColorStepDto::MATCH => language.pick("Color igualado", "Matched color").into(),
        name => name.into(),
    };
    if step.look.is_empty() {
        label
    } else {
        format!("{label} · {}", step.look)
    }
}

impl Coloring {
    pub(super) fn step_list<'a>(
        &'a self,
        clip: &'a ClipDto,
        has: &dyn Fn(&str) -> bool,
        language: Language,
    ) -> Vec<View<'a>> {
        let steps = self.steps(clip);
        let mut content = Vec::new();
        for index in 0..steps.len() {
            let edited = Edited { steps, index };
            content.push(self.step_title(&edited, language));
            if self.opened == Some(edited.step().id) {
                content.extend(self.opened_step(&edited, clip, has, language));
            }
        }
        let pick = |spanish, english| language.pick(spanish, english);
        let is_free = steps.len() < ColorStepDto::MOST;
        let with = |tone| {
            let step = ColorStepDto {
                tone,
                ..ColorStepDto::default()
            };
            let steps = steps.iter().cloned().chain([step]).collect();
            is_free.then_some(Message::Chosen(steps))
        };
        let mut starts = vec![small(
            pick("+ Añadir un paso", "+ Add a step"),
            false,
            with(None),
        )];
        if has("color.tone") {
            starts.extend([
                small(
                    pick("+ Solo la piel", "+ Only skin"),
                    false,
                    with(Some(ToneDto::SKIN)),
                ),
                small(
                    pick("+ Solo el cielo", "+ Only the sky"),
                    false,
                    with(Some(ToneDto::SKY)),
                ),
            ]);
        }
        content.push(list(starts));
        content
    }

    fn step_title<'a>(&self, edited: &Edited<'a>, language: Language) -> View<'a> {
        let (step, index) = (edited.step(), edited.index);
        let is_open = self.opened == Some(step.id);
        let moved = |to: Option<usize>| {
            let to = to.filter(|to| *to < edited.steps.len())?;
            let mut steps = edited.steps.to_vec();
            steps.swap(index, to);
            Some(Message::Chosen(steps))
        };
        let mut left = edited.steps.to_vec();
        left.remove(index);
        let enable = edited.chosen(|step| step.enabled = !step.enabled);
        row![
            button(text(title(step, index + 1, language)).size(12).width(Fill))
                .padding([4, 8])
                .width(Fill)
                .style(style::toggle(is_open))
                .on_press(send(Message::Opened((!is_open).then_some(step.id)))),
            small(
                if step.enabled {
                    language.pick("Sí", "On")
                } else {
                    language.pick("No", "Off")
                },
                step.enabled,
                Some(enable)
            ),
            small("▲", false, moved(index.checked_sub(1))),
            small("▼", false, moved(Some(index + 1))),
            small("✕", false, Some(Message::Chosen(left))),
        ]
        .spacing(4)
        .align_y(Center)
        .into()
    }

    fn opened_step<'a>(
        &self,
        edited: &Edited<'a>,
        clip: &ClipDto,
        has: &dyn Fn(&str) -> bool,
        language: Language,
    ) -> Vec<View<'a>> {
        let pick = |spanish, english| language.pick(spanish, english);
        let mut content = Vec::new();
        if has("color.steps") {
            content.push(name_of(edited, language));
            content.push(
                edited.level(pick("Fuerza", "Strength"), 0.0..=100.0, 100.0, |own| {
                    &mut own.strength
                }),
            );
            content.extend(edited.basics(language));
        }
        if has("color.curves") {
            let drawn = edited.drawn(ColorLineDto::TONES, self.tones, language);
            content.push(section(pick("Curvas", "Curves"), drawn));
        }
        if has("color.hue-curves") {
            let drawn = edited.drawn(ColorLineDto::CHANGES, self.changes, language);
            content.push(section(pick("Curvas por tono", "Curves by hue"), drawn));
        }
        if has("color.tone") {
            let picker = edited.picker(self, language);
            content.push(section(pick("Solo un tono", "Only one tone"), picker));
        }
        if has("color.steps") {
            let follows = !matches!(clip.kind, ClipKind::Nested { .. });
            let mask = edited.mask(follows, language);
            content.push(section(pick("Solo en una zona", "Only in one area"), mask));
        }
        content
    }
}

fn name_of<'a>(edited: &Edited<'a>, language: Language) -> View<'a> {
    let (steps, index) = (edited.steps.to_vec(), edited.index);
    let shown = match &*edited.steps[index].name {
        ColorStepDto::BALANCE | ColorStepDto::MATCH => "",
        name => name,
    };
    let typed = move |name: String| -> editor::Message {
        let mut steps = steps.clone();
        steps[index].name = name.chars().take(60).collect();
        send(Message::Moved(steps))
    };
    text_input(language.pick("Nombre del paso", "Name of the step"), shown)
        .on_input(typed)
        .on_submit(send(Message::Settled))
        .size(12)
        .into()
}
