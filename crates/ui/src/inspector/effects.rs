use super::{Group, Inspected, Property, control, heading};
use crate::brand;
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

const FEW: usize = 4;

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
    with_shaped: bool,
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
    let is_useful = |curve: Curve| {
        (curve != Curve::Hold || group != Group::Transition)
            && (with_shaped || current.is_shaped() || !curve.is_shaped())
    };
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

    pub(super) fn worked(&self, language: Language, playhead: i64) -> Vec<Element<'_, Message>> {
        if self.track != TrackType::Video {
            return Vec::new();
        }
        let mut content = self.effects(language, playhead);
        if self.has("effect.presets") {
            content.push(self.saved_effects(language));
        }
        if self.source.kind != ClipKind::Adjustment {
            content.extend(self.moves(language, playhead));
            if self.has("effect.blend") {
                content.push(self.blend(language));
            }
        }
        content.extend(self.transitions(language));
        content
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

    fn offered<'a>(
        &'a self,
        section: Section,
        label: &'static str,
        offers: Vec<(&'static str, Element<'a, Message>)>,
    ) -> Option<Element<'a, Message>> {
        if offers.is_empty() {
            return None;
        }
        let is_short = offers.len() <= FEW;
        let title = if is_short {
            text(label).size(12).style(style::muted).into()
        } else {
            self.opener(section, label)
        };
        let is_open = is_short || self.unfolded == Some(section);
        let shown: Vec<_> = offers
            .into_iter()
            .filter(|(id, _)| is_open || self.visible.is_revealed(id))
            .map(|(_, offer)| offer)
            .collect();
        let shown = (!shown.is_empty()).then(|| choices(list(shown.into_iter())));
        Some(column![title].push(shown).spacing(6).into())
    }

    fn effects(&self, language: Language, playhead: i64) -> Vec<Element<'_, Message>> {
        let mut content = Vec::new();
        let last = self.source.effects.len().saturating_sub(1);
        for (index, effect) in self.source.effects.iter().enumerate() {
            content.push(self.effect_title(language, effect, index, last));
            if effect.enabled {
                content.push(self.effect_values(language, effect, playhead));
            }
        }
        let is_media = matches!(self.source.kind, ClipKind::Asset { .. });
        let offers = EffectKindDto::ALL
            .into_iter()
            .filter(|kind| is_media || *kind != EffectKindDto::BackgroundFill)
            .filter(|kind| self.visible.shows(kind.option_id()))
            .map(|kind| {
                let add = self.change_effect(EffectChangeDto::Add { kind });
                let label = said(kind.name(), language);
                (kind.option_id(), small(label, false, Some(add)))
            });
        let label = language.pick("Añadir un efecto", "Add an effect");
        content.extend(self.offered(Section::Effects, label, offers.collect()));
        if !content.is_empty() {
            content.insert(0, heading(language.pick("Efectos", "Effects")));
        }
        content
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
            let painted = |color| {
                self.change_effect(EffectChangeDto::SetColor {
                    effect: effect.id,
                    index,
                    color,
                })
            };
            let label = language.pick("Color", "Color");
            content = content.push(brand::swatches(label, &self.kit, *chosen, painted));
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

    fn moves(&self, language: Language, playhead: i64) -> Option<Element<'_, Message>> {
        let last = self.source.duration_ticks;
        let at_ticks = (playhead - self.source.start_ticks).clamp(0, last);
        let offers = MoveDto::ALL
            .into_iter()
            .filter(|style| self.visible.shows(style.option_id()))
            .map(|style| {
                let command = TimelineCommandDto::ApplyMove {
                    clip: self.clip,
                    style,
                    at_ticks,
                };
                let label = said(style.name(), language);
                let offer = small(label, false, Some(Message::Edit(command)));
                (style.option_id(), offer)
            });
        let title = language.pick("Movimientos preparados", "Ready-made movements");
        let offered = self.offered(Section::Moves, title, offers.collect())?;
        let hint = language.pick(
            "Crean fotogramas clave que luego puedes cambiar en Imagen.",
            "They create keyframes that you can change later in Picture.",
        );
        let hint = (self.unfolded == Some(Section::Moves))
            .then(|| text(hint).size(11).style(style::muted));
        Some(column![offered].push(hint).spacing(6).into())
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

    fn transitions(&self, language: Language) -> Option<Element<'_, Message>> {
        let mut styles = TransitionStyle::ALL.to_vec();
        styles.retain(|style| self.has(style.option_id()));
        if styles.is_empty() {
            if !self.has("transition.start") {
                return None;
            }
            styles.push(TransitionStyle::Dissolve);
        }
        let title = heading(language.pick("Transición de entrada", "Transition in"));
        let label = self.transition.map_or_else(
            || language.pick("Ninguna", "None"),
            |transition| said(transition.style.name(), language),
        );
        let half = (self.source.duration_ticks / 2).clamp(1, TICKS_PER_SECOND / 2);
        let offers = styles.into_iter().map(|style| {
            let next = TransitionDto {
                style,
                duration_ticks: self.transition.map_or(half, |known| known.duration_ticks),
                curve: self.transition.map_or_default(|known| known.curve),
            };
            let is_chosen = self.transition.is_some_and(|known| known.style == style);
            let command = Message::Edit(self.transition_command(Some(next)));
            let offer = small(said(style.name(), language), is_chosen, Some(command));
            (style.option_id(), offer)
        });
        let none = small(
            language.pick("Ninguna", "None"),
            self.transition.is_none(),
            Some(Message::Edit(self.transition_command(None))),
        );
        let offers = std::iter::once(("transition.start", none)).chain(offers);
        let offered = self.offered(Section::Transitions, label, offers.collect());
        let mut content = column![title].push(offered).spacing(6);
        let Some(transition) = self.transition else {
            return Some(content.into());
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
            .push(curve_choices(
                transition.curve,
                Group::Transition,
                language,
                self.has("effect.curve"),
            ));
        if matches!(transition.curve, Curve::Custom(_)) {
            content = content.push(easing::editor(curve, Group::Transition, language));
        }
        Some(content.into())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{pressed, zooming};
    use super::*;
    use crate::toolbox::Visible;
    use contracts::{
        EffectParameterDto, EffectValueDto, KeyframeDto, PickedByDto, StartSetDto, ToolViewDto,
    };
    use iced_test::simulator;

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

    #[test]
    fn a_simple_screen_offers_only_its_transitions_and_what_the_clip_already_has() {
        let view = ToolViewDto::of(StartSetDto::Basic, PickedByDto::Start);
        let inspected = glowing().showing(Visible::of(view));
        let absent = |label| {
            let shown = inspected.view(Language::Spanish, 0, None, Box::leak(Box::default()));
            simulator(shown).find(label).is_err()
        };
        assert!(!absent("Disolvencia") && !absent("Resplandor"));
        for hidden in ["Iris", "Modo de fusión", "Añadir un efecto", "A medida"] {
            assert!(absent(hidden), "{hidden}");
        }
    }
}
