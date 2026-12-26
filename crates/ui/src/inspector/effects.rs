use super::{Group, Inspected, Property, SWATCHES, control, heading};
use crate::easing;
use crate::editor::Message;
use crate::focus::{button, choices};
use crate::style;
use crate::texts::Language;
use contracts::{
    BlendDto, ClipKind, Curve, EffectChangeDto, EffectDto, EffectKindDto, EffectPresetDto,
    LookProperty, MoveDto, TICKS_PER_SECOND, TimelineCommandDto, TrackType, TransitionDto,
    TransitionStyle, Words,
};
use iced::widget::{Column, Row, column, row, text, text_input};
use iced::{Center, Element, Fill};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Effects,
    Presets,
    Moves,
    Blend,
    Transitions,
}

#[derive(Clone, Debug)]
pub(crate) enum PresetMessage {
    Loaded(contracts::Result<Vec<EffectPresetDto>>),
    Named(String),
    Save(Uuid),
    Forget(String),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Presets {
    pub(crate) known: Vec<EffectPresetDto>,
    pub(crate) name: String,
}

const fn said(words: Words, language: Language) -> &'static str {
    language.pick(words.spanish, words.english)
}

fn small(label: &str, active: bool, message: Option<Message>) -> Element<'_, Message> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::toggle(active))
        .on_press_maybe(message)
        .into()
}

fn list<'a>(buttons: impl Iterator<Item = Element<'a, Message>>) -> Element<'a, Message> {
    Row::new().extend(buttons).spacing(4).wrap().into()
}

pub(super) fn curve_choices<'a>(
    current: Curve,
    group: Group,
    language: Language,
) -> Element<'a, Message> {
    let custom = Curve::Custom(current.handles());
    let options = [
        (language.pick("Lineal", "Linear"), Curve::Linear),
        (language.pick("Suave", "Smooth"), Curve::Smooth),
        (language.pick("Acelera", "Ease in"), Curve::EaseIn),
        (language.pick("Frena", "Ease out"), Curve::EaseOut),
        (language.pick("Fija", "Hold"), Curve::Hold),
        (language.pick("A medida", "Custom"), custom),
    ];
    let is_useful = |curve| curve != Curve::Hold || group != Group::Transition;
    let buttons = options
        .into_iter()
        .filter(|(_, curve)| is_useful(*curve))
        .map(|(label, curve)| {
            let chosen = Message::CurveChosen(curve, group);
            small(label, current == curve, Some(chosen))
        });
    choices(list(buttons)).into()
}

impl Inspected {
    pub(crate) fn set_presets(&mut self, presets: Presets) {
        self.presets = presets;
    }

    pub(crate) fn unfold(&mut self, section: Section) {
        self.unfolded = (self.unfolded != Some(section)).then_some(section);
    }

    pub(crate) const fn set_curve(&mut self, handles: [i16; 4], group: Group) {
        self.handles = Some((handles, group));
    }

    pub(crate) fn drawn_curve(&self, group: Group) -> Option<Curve> {
        let (handles, _) = self.handles.filter(|(_, own)| *own == group)?;
        Some(Curve::Custom(handles))
    }

    pub(super) fn worked(&self, language: Language, playhead: i64) -> Option<Element<'_, Message>> {
        if self.track != TrackType::Video {
            return None;
        }
        let is_adjustment = self.source.kind == ClipKind::Adjustment;
        let mut content = column![
            self.effects(language, playhead),
            self.saved_effects(language),
        ]
        .spacing(8);
        if !is_adjustment {
            content = content
                .push(self.moves(language, playhead))
                .push(self.blend(language));
        }
        Some(content.push(self.transitions(language)).into())
    }

    fn change_effect(&self, change: EffectChangeDto) -> Message {
        Message::Edit(TimelineCommandDto::ChangeEffects {
            clip: self.clip,
            change,
        })
    }

    fn opener(&self, section: Section, label: &'static str) -> Element<'_, Message> {
        let is_open = self.unfolded == Some(section);
        button(row![
            text(label).size(12).width(Fill),
            text(if is_open { "▴" } else { "▾" }).size(12)
        ])
        .padding([4, 8])
        .width(Fill)
        .style(style::quiet)
        .on_press(Message::Unfolded(section))
        .into()
    }

    fn effects(&self, language: Language, playhead: i64) -> Element<'_, Message> {
        let mut content = column![heading(language.pick("Efectos", "Effects"))].spacing(6);
        let last = self.source.effects.len().saturating_sub(1);
        for (index, effect) in self.source.effects.iter().enumerate() {
            content = content.push(self.effect_title(language, effect, index, last));
            if effect.enabled {
                content = content.push(self.effect_values(language, effect, playhead));
            }
        }
        content = content.push(self.opener(
            Section::Effects,
            language.pick("Añadir un efecto", "Add an effect"),
        ));
        if self.unfolded == Some(Section::Effects) {
            let is_media = matches!(self.source.kind, ClipKind::Asset { .. });
            let kinds = EffectKindDto::ALL.into_iter();
            let kinds = kinds.filter(|kind| is_media || *kind != EffectKindDto::BackgroundFill);
            content = content.push(list(kinds.map(|kind| {
                let add = self.change_effect(EffectChangeDto::Add { kind });
                small(said(kind.name(), language), false, Some(add))
            })));
        }
        content.into()
    }

    fn effect_title(
        &self,
        language: Language,
        effect: &EffectDto,
        index: usize,
        last: usize,
    ) -> Element<'_, Message> {
        let id = effect.id;
        let enable = self.change_effect(EffectChangeDto::Enable {
            effect: id,
            enabled: !effect.enabled,
        });
        let place = |position| {
            let effect = id;
            self.change_effect(EffectChangeDto::Place { effect, position })
        };
        let up = (index > 0).then(|| place(index - 1));
        let down = (index < last).then(|| place(index + 1));
        let remove = self.change_effect(EffectChangeDto::Remove { effect: id });
        row![
            button(
                text(said(effect.kind.name(), language))
                    .size(12)
                    .width(Fill)
            )
            .padding([4, 8])
            .width(Fill)
            .style(style::toggle(effect.enabled))
            .on_press(enable),
            small("▲", false, up),
            small("▼", false, down),
            small("✕", false, Some(remove)),
        ]
        .spacing(4)
        .align_y(Center)
        .into()
    }

    fn effect_values(
        &self,
        language: Language,
        effect: &EffectDto,
        playhead: i64,
    ) -> Element<'_, Message> {
        let mut content = Column::new().spacing(6);
        let mut current = None;
        for value in &effect.values {
            let property = LookProperty::Effect(effect.id, value.parameter);
            let here = self
                .moment(playhead)
                .and_then(|at| self.keyframe_here(property, at));
            current = current.or(here);
            content = content.push(
                row![
                    self.diamond(property, here, playhead),
                    control(
                        said(value.parameter.name(), language),
                        Property::Effect(effect.id, value.parameter),
                        value.least..=value.most,
                        self.shown(property, playhead),
                        1.0,
                    )
                ]
                .spacing(4)
                .align_y(Center),
            );
        }
        for (index, chosen) in effect.colors.iter().enumerate() {
            let swatches = SWATCHES.into_iter().map(|color| {
                let change = EffectChangeDto::SetColor {
                    effect: effect.id,
                    index,
                    color,
                };
                button(text(if color == *chosen { "✓" } else { " " }).size(11))
                    .width(24)
                    .height(24)
                    .padding([4, 6])
                    .style(move |_, _| style::swatch(color))
                    .on_press(self.change_effect(change))
                    .into()
            });
            content = content.push(list(swatches));
        }
        let group = Group::Effect(effect.id);
        if self.keyframes_shown(group).next().is_some() {
            content = content.push(self.keyframes(language, playhead, current, group));
        }
        content.into()
    }

    fn saved_effects(&self, language: Language) -> Element<'_, Message> {
        let title = language.pick("Efectos guardados", "Saved effects");
        let mut content = column![self.opener(Section::Presets, title)].spacing(6);
        if self.unfolded != Some(Section::Presets) {
            return content.into();
        }
        for preset in &self.presets.known {
            let apply = self.change_effect(EffectChangeDto::Use {
                content: preset.content.clone(),
            });
            let forget = Message::Presets(PresetMessage::Forget(preset.name.clone()));
            content = content.push(
                row![
                    button(text(&preset.name).size(12).width(Fill))
                        .padding([4, 8])
                        .width(Fill)
                        .style(style::quiet)
                        .on_press(apply),
                    small("✕", false, Some(forget)),
                ]
                .spacing(4),
            );
        }
        if self.source.effects.is_empty() {
            let hint = language.pick(
                "Pon efectos en este clip para poder guardarlos.",
                "Put effects on this clip to be able to save them.",
            );
            return content.push(text(hint).size(11).style(style::muted)).into();
        }
        let save = Message::Presets(PresetMessage::Save(self.clip));
        let can_save = !self.presets.name.trim().is_empty();
        let name = language.pick("Nombre para guardar los de este clip", "Name to save these");
        content
            .push(
                row![
                    text_input(name, &self.presets.name)
                        .on_input(|name| Message::Presets(PresetMessage::Named(name)))
                        .on_submit_maybe(can_save.then(|| save.clone()))
                        .size(12),
                    small(
                        language.pick("Guardar", "Save"),
                        false,
                        can_save.then_some(save)
                    ),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .into()
    }

    fn moves(&self, language: Language, playhead: i64) -> Element<'_, Message> {
        let title = language.pick("Movimientos preparados", "Ready-made movements");
        let content = column![self.opener(Section::Moves, title)].spacing(6);
        if self.unfolded != Some(Section::Moves) {
            return content.into();
        }
        let last = self.source.duration_ticks;
        let at_ticks = (playhead - self.source.start_ticks).clamp(0, last);
        let hint = language.pick(
            "Crean fotogramas clave que luego puedes cambiar en Imagen.",
            "They create keyframes that you can change later in Picture.",
        );
        content
            .push(list(MoveDto::ALL.into_iter().map(|style| {
                let command = TimelineCommandDto::ApplyMove {
                    clip: self.clip,
                    style,
                    at_ticks,
                };
                let label = said(style.name(), language);
                small(label, false, Some(Message::Edit(command)))
            })))
            .push(text(hint).size(11).style(style::muted))
            .into()
    }

    fn blend(&self, language: Language) -> Element<'_, Message> {
        let current = self.source.blend;
        let mut content = column![
            heading(language.pick("Modo de fusión", "Blend mode")),
            self.opener(Section::Blend, said(current.name(), language)),
        ]
        .spacing(6);
        if self.unfolded == Some(Section::Blend) {
            let modes = BlendDto::ALL.into_iter().map(|blend| {
                let clip = self.clip;
                let command = TimelineCommandDto::SetBlend { clip, blend };
                let label = said(blend.name(), language);
                small(label, current == blend, Some(Message::Edit(command)))
            });
            content = content.push(choices(list(modes)));
        }
        content.into()
    }

    pub(super) fn transition_command(
        &self,
        transition: Option<TransitionDto>,
    ) -> TimelineCommandDto {
        TimelineCommandDto::SetTransition {
            clip: self.clip,
            transition,
        }
    }

    fn transitions(&self, language: Language) -> Element<'_, Message> {
        let title = heading(language.pick("Transición de entrada", "Transition in"));
        let label = self.transition.map_or_else(
            || language.pick("Ninguna", "None"),
            |transition| said(transition.style.name(), language),
        );
        let mut content = column![title, self.opener(Section::Transitions, label)].spacing(6);
        if self.unfolded == Some(Section::Transitions) {
            let half = (self.source.duration_ticks / 2).clamp(1, TICKS_PER_SECOND / 2);
            let styles = TransitionStyle::ALL.into_iter().map(|style| {
                let next = TransitionDto {
                    style,
                    duration_ticks: self.transition.map_or(half, |known| known.duration_ticks),
                    curve: self.transition.map_or_default(|known| known.curve),
                };
                let is_chosen = self.transition.is_some_and(|known| known.style == style);
                let command = Message::Edit(self.transition_command(Some(next)));
                small(said(style.name(), language), is_chosen, Some(command))
            });
            let none = Message::Edit(self.transition_command(None));
            let none = small(
                language.pick("Ninguna", "None"),
                self.transition.is_none(),
                Some(none),
            );
            content = content.push(choices(list(std::iter::once(none).chain(styles))));
        }
        let Some(transition) = self.transition else {
            return content.into();
        };
        let curve = self
            .drawn_curve(Group::Transition)
            .unwrap_or(transition.curve);
        content = content
            .push(control(
                language.pick("Segundos", "Seconds"),
                Property::TransitionLength,
                0.1..=3.0,
                super::seconds(transition.duration_ticks),
                0.05,
            ))
            .push(curve_choices(transition.curve, Group::Transition, language));
        if matches!(transition.curve, Curve::Custom(_)) {
            content = content.push(easing::editor(curve, Group::Transition, language));
        }
        content.into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{pressed, zooming};
    use super::*;
    use contracts::{EffectParameterDto, EffectValueDto, KeyframeDto};

    fn glowing() -> Inspected {
        let mut inspected = zooming();
        let effect = |kind| EffectDto {
            id: Uuid::now_v7(),
            kind,
            enabled: true,
            values: vec![EffectValueDto {
                parameter: EffectParameterDto::Amount,
                value: 50.0,
                least: 0.0,
                most: 100.0,
            }],
            colors: Vec::new(),
        };
        inspected.source.effects = vec![effect(EffectKindDto::Glow), effect(EffectKindDto::Grain)];
        inspected
    }

    #[test]
    fn effects_are_added_from_a_folded_list_and_changed_in_place() {
        let mut inspected = glowing();
        let opened = pressed(&inspected, 0, "Añadir un efecto");
        assert!(matches!(opened[..], [Message::Unfolded(Section::Effects)]));
        inspected.unfold(Section::Effects);
        let added = pressed(&inspected, 0, "Desenfoque");
        let [Message::Edit(TimelineCommandDto::ChangeEffects { change, .. })] = &added[..] else {
            panic!("expected a new effect, got {added:?}");
        };
        let kind = EffectKindDto::GaussianBlur;
        assert_eq!(*change, EffectChangeDto::Add { kind });
        inspected.unfold(Section::Effects);
        let off = pressed(&inspected, 0, "Grano de película");
        assert!(matches!(
            &off[..],
            [Message::Edit(TimelineCommandDto::ChangeEffects {
                change: EffectChangeDto::Enable { enabled: false, .. },
                ..
            })]
        ));
    }

    #[test]
    fn an_effect_value_is_fixed_until_it_has_keyframes() {
        let mut inspected = glowing();
        let start = inspected.source.start_ticks;
        let id = inspected.source.effects[0].id;
        let parameter = EffectParameterDto::Amount;
        let property = Property::Effect(id, parameter);
        inspected.set(property, 70.0);
        let command = inspected.command(property, start);
        let expected = EffectChangeDto::SetValue {
            effect: id,
            parameter,
            value: 70.0,
        };
        assert!(matches!(
            command,
            Some(TimelineCommandDto::ChangeEffects { change, .. }) if change == expected
        ));
        inspected.source.keyframes.push(KeyframeDto {
            property: LookProperty::Effect(id, parameter),
            at_ticks: 0,
            value: 10.0,
            curve: Curve::Smooth,
        });
        assert!(matches!(
            inspected.command(property, start),
            Some(TimelineCommandDto::SetKeyframe { keyframe, .. }) if keyframe.value > 69.0
        ));
        let curve = Curve::Custom([10, 0, 90, 100]);
        assert_eq!(inspected.curves(curve, Group::Effect(id), start).len(), 1);
    }

    #[test]
    fn a_transition_keeps_its_length_when_the_style_or_the_curve_changes() {
        let mut inspected = zooming();
        inspected.transition = Some(TransitionDto {
            style: TransitionStyle::Dissolve,
            duration_ticks: 123,
            curve: Curve::Linear,
        });
        inspected.unfold(Section::Transitions);
        let chosen = pressed(&inspected, 0, "Iris");
        assert!(matches!(
            chosen[..],
            [Message::Edit(TimelineCommandDto::SetTransition {
                transition: Some(TransitionDto {
                    style: TransitionStyle::Iris,
                    duration_ticks: 123,
                    ..
                }),
                ..
            })]
        ));
        inspected.set_curve([20, 0, 80, 100], Group::Transition);
        assert_eq!(inspected.drawn_curve(Group::Picture), None);
        let curve = inspected.drawn_curve(Group::Transition).unwrap();
        let changed = inspected.curves(curve, Group::Transition, 0);
        assert!(matches!(
            changed[..],
            [TimelineCommandDto::SetTransition {
                transition: Some(TransitionDto {
                    curve: Curve::Custom([20, 0, 80, 100]),
                    ..
                }),
                ..
            }]
        ));
    }
}
