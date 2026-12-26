use super::{Inspected, Property, heading};
use crate::editor::Message;
use crate::focus::{button, choices, slider};
use crate::style;
use crate::texts::Language;
use contracts::{
    EqualizerPresetDto, SoundEffectDto, SoundEffectsDto, SoundValueDto, TimelineCommandDto,
    VolumeDto, Words,
};
use iced::widget::{Column, Row, column, row, text};
use iced::{Center, Element, Fill};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    Clip,
    Track(Uuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fold {
    Track(Uuid),
    Bands(Holder),
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Folds {
    track: Option<Uuid>,
    bands: Option<Holder>,
}

const fn said(words: Words, language: Language) -> &'static str {
    language.pick(words.spanish, words.english)
}

const fn step(value: SoundValueDto) -> f32 {
    match value {
        SoundValueDto::BandSharpness(_)
        | SoundValueDto::CompressorRatio
        | SoundValueDto::CompressorAttack
        | SoundValueDto::ReverbLength => 0.1,
        SoundValueDto::CompressorRelease
        | SoundValueDto::GateRelease
        | SoundValueDto::ReverbAmount
        | SoundValueDto::Pan => 1.0,
        _ => 0.5,
    }
}

fn written(value: SoundValueDto, amount: f32, language: Language) -> String {
    let is_off = match value {
        SoundValueDto::LowCut => amount <= *value.range().start(),
        SoundValueDto::HighCut => amount >= *value.range().end(),
        _ => false,
    };
    if is_off {
        language.pick("no", "off").into()
    } else if value.is_frequency() || step(value) >= 1.0 {
        format!("{amount:.0}")
    } else {
        format!("{amount:.1}")
    }
}

fn dial<'a>(
    holder: Holder,
    value: SoundValueDto,
    amount: f32,
    language: Language,
) -> Element<'a, Message> {
    let property = Property::Sound(holder, value);
    let (least, most) = (*value.range().start(), *value.range().end());
    let bar = if value.is_frequency() {
        slider(least.ln()..=most.ln(), amount.ln(), move |turned| {
            Message::Adjusting(property, turned.exp().round().clamp(least, most))
        })
        .step(0.01)
    } else {
        slider(least..=most, amount, move |amount| {
            Message::Adjusting(property, amount)
        })
        .step(step(value))
    };
    row![
        text(said(value.name(), language)).size(12).width(76),
        bar.on_release(Message::Adjusted(property)),
        text(written(value, amount, language)).size(12).width(44),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

fn small<'a>(label: &'static str, active: bool, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 8])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

impl Inspected {
    pub(crate) fn keep_folds(&mut self, before: Option<&Self>) {
        if let Some(before) = before.filter(|before| before.clip == self.clip) {
            self.folds = before.folds;
        }
    }

    pub(crate) fn fold(&mut self, fold: Fold) {
        let swap = |is_open: bool| !is_open;
        match fold {
            Fold::Track(track) => {
                self.folds.track = swap(self.folds.track == Some(track)).then_some(track);
            }
            Fold::Bands(holder) => {
                self.folds.bands = swap(self.folds.bands == Some(holder)).then_some(holder);
            }
        }
    }

    pub(crate) fn open_track(&mut self, track: Uuid) {
        self.folds.track = Some(track);
    }

    fn effects_of(&self, holder: Holder) -> SoundEffectsDto {
        match holder {
            Holder::Clip => self.volume.effects,
            Holder::Track(id) => self
                .mixer
                .iter()
                .find(|track| track.id == id)
                .map_or_else(SoundEffectsDto::default, |track| track.effects),
        }
    }

    pub(super) fn turn(&mut self, holder: Holder, value: SoundValueDto, amount: f32) {
        match holder {
            Holder::Clip => self.volume.effects.set(value, amount),
            Holder::Track(id) => {
                if let Some(track) = self.mixer.iter_mut().find(|track| track.id == id) {
                    track.effects.set(value, amount);
                }
            }
        }
    }

    pub(super) fn sound_command(
        &self,
        holder: Holder,
        effects: SoundEffectsDto,
    ) -> Option<TimelineCommandDto> {
        match holder {
            Holder::Clip => Some(TimelineCommandDto::SetVolume {
                clip: self.clip,
                volume: VolumeDto {
                    effects,
                    ..self.volume
                },
            }),
            Holder::Track(id) => {
                let track = self.mixer.iter().find(|track| track.id == id)?;
                let mut track = track.clone();
                track.effects = effects;
                Some(track.command())
            }
        }
    }

    pub(super) fn turned(&self, holder: Holder) -> Option<TimelineCommandDto> {
        self.sound_command(holder, self.effects_of(holder))
    }

    fn change(&self, holder: Holder, effects: SoundEffectsDto) -> Message {
        self.sound_command(holder, effects)
            .map_or(Message::Ignored, Message::Edit)
    }

    pub(super) fn clip_effects(&self, language: Language) -> Vec<Element<'_, Message>> {
        SoundEffectDto::ALL
            .into_iter()
            .filter(|effect| self.has(effect.option_id()))
            .map(|effect| self.sound_effect(Holder::Clip, effect, language))
            .collect()
    }

    pub(super) fn track_effects(&self, language: Language) -> Vec<Element<'_, Message>> {
        if !self.has("track.sound-effects") {
            return Vec::new();
        }
        let title = language.pick("Efectos de cada pista", "Effects of each track");
        let mut content = vec![heading(title)];
        for track in &self.mixer {
            let is_open = self.folds.track == Some(track.id);
            let opener = button(row![
                text(&track.name).size(12).width(Fill),
                text(if is_open { "▴" } else { "▾" }).size(12)
            ])
            .padding([4, 8])
            .width(Fill)
            .style(style::toggle(!track.effects.is_untouched()))
            .on_press(Message::Folded(Fold::Track(track.id)));
            content.push(opener.into());
            if is_open {
                let holder = Holder::Track(track.id);
                let effects = SoundEffectDto::ALL.into_iter();
                content.extend(effects.map(|effect| self.sound_effect(holder, effect, language)));
            }
        }
        content
    }

    fn sound_effect(
        &self,
        holder: Holder,
        effect: SoundEffectDto,
        language: Language,
    ) -> Element<'_, Message> {
        let effects = self.effects_of(holder);
        let dials = |values: Vec<SoundValueDto>| {
            let known = values.into_iter().filter_map(move |value| {
                let amount = effects.value(value)?;
                Some(dial(holder, value, amount, language))
            });
            known.collect::<Vec<_>>()
        };
        if effect == SoundEffectDto::Pan {
            return Column::with_children(dials(vec![SoundValueDto::Pan])).into();
        }
        let is_on = effects.has(effect);
        let toggled = self.change(holder, effects.with(effect, !is_on));
        let mut content = column![small(said(effect.name(), language), is_on, toggled)].spacing(6);
        if !is_on {
            return content.into();
        }
        if effect != SoundEffectDto::Equalizer {
            return content.extend(dials(effect.values().collect())).into();
        }
        let presets = EqualizerPresetDto::ALL.into_iter().map(|preset| {
            let chosen = Some(preset.equalizer());
            let changed = SoundEffectsDto {
                equalizer: chosen,
                ..effects
            };
            let message = self.change(holder, changed);
            small(
                said(preset.name(), language),
                effects.equalizer == chosen,
                message,
            )
        });
        let is_open = self.folds.bands == Some(holder);
        let bands = language.pick("Bandas", "Bands");
        content = content
            .push(choices(Row::new().extend(presets).spacing(4).wrap()))
            .extend(dials(vec![SoundValueDto::LowCut, SoundValueDto::HighCut]))
            .push(small(bands, is_open, Message::Folded(Fold::Bands(holder))));
        if is_open {
            for index in 0..3 {
                let name = text(format!("{} {}", language.pick("Banda", "Band"), index + 1));
                content = content
                    .push(name.size(11).style(style::muted))
                    .extend(dials(vec![
                        SoundValueDto::BandHz(index),
                        SoundValueDto::BandGain(index),
                        SoundValueDto::BandSharpness(index),
                    ]));
            }
        }
        content.into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{pressed, zooming};
    use super::*;
    use contracts::{ClipKind, TrackDto, TrackType};

    fn sounding() -> Inspected {
        let mut inspected = zooming();
        inspected.source.kind = ClipKind::Asset {
            asset_id: Uuid::now_v7(),
            source_start_ticks: 0,
        };
        inspected.track = TrackType::Audio;
        inspected.is_media = true;
        inspected.text = None;
        inspected.mixer = vec![TrackDto {
            id: Uuid::now_v7(),
            kind: TrackType::Audio,
            name: "Música".into(),
            locked: false,
            muted: false,
            solo: false,
            hidden: false,
            gain_db: -3.0,
            effects: SoundEffectsDto::default(),
            clips: Vec::new(),
        }];
        inspected
    }

    #[test]
    fn a_preset_and_the_effects_of_a_clip_are_one_edit_each() {
        let mut inspected = sounding();
        let sent = pressed(&inspected, 0, "Compresor");
        let [Message::Edit(TimelineCommandDto::SetVolume { volume, .. })] = &sent[..] else {
            panic!("{sent:?}");
        };
        assert!(volume.effects.compressor.is_some());
        inspected.volume.effects = SoundEffectsDto::default().with(SoundEffectDto::Equalizer, true);
        let sent = pressed(&inspected, 0, "Teléfono");
        let [Message::Edit(TimelineCommandDto::SetVolume { volume, .. })] = &sent[..] else {
            panic!("{sent:?}");
        };
        let phone = EqualizerPresetDto::Phone.equalizer();
        assert_eq!(volume.effects.equalizer, Some(phone));
    }

    #[test]
    fn the_effects_of_a_track_unfold_and_keep_its_volume() {
        let mut inspected = sounding();
        let id = inspected.mixer[0].id;
        let sent = pressed(&inspected, 0, "▾");
        assert!(matches!(sent[..], [Message::Folded(Fold::Track(track))] if track == id));
        inspected.fold(Fold::Track(id));
        let mut again = sounding();
        again.clip = inspected.clip;
        again.keep_folds(Some(&inspected));
        assert_eq!(again.folds.track, Some(id));
        inspected.turn(Holder::Track(id), SoundValueDto::ReverbAmount, 40.0);
        let property = Property::Sound(Holder::Track(id), SoundValueDto::ReverbAmount);
        let Some(TimelineCommandDto::SetTrack {
            track,
            gain_db,
            effects,
            ..
        }) = inspected.command(property, 0)
        else {
            panic!("a track is changed");
        };
        assert_eq!(track, id);
        assert!((gain_db + 3.0).abs() < 1e-6);
        assert!((effects.reverb.unwrap().amount_percent - 40.0).abs() < 1e-6);
    }
}
