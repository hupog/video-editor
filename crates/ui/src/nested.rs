use crate::editor::Message;
use crate::focus::{self, button};
use crate::style;
use crate::texts::Language;
use contracts::{AttributeGroup, ClipDto, ClipKind, TimelineCommandDto, TimelineDto};
use iced::widget::{container, row, text};
use iced::{Center, Element, Fill};
use std::sync::Arc;
use uuid::Uuid;

struct Level {
    sequence: Uuid,
    playhead: i64,
}

#[derive(Default)]
pub(crate) struct Nested {
    whole: Option<Arc<TimelineDto>>,
    levels: Vec<Level>,
}

#[derive(Clone, Debug)]
pub(crate) enum Answer {
    Unnest,
    Keep,
}

pub(crate) struct Unnesting {
    clip: Uuid,
    lost: Vec<AttributeGroup>,
}

impl Unnesting {
    pub(crate) fn of(timeline: &TimelineDto, commands: &[TimelineCommandDto]) -> Option<Self> {
        let [TimelineCommandDto::Unnest { clip }] = commands else {
            return None;
        };
        let lost = timeline.lost_by_unnesting(*clip);
        (!lost.is_empty()).then_some(Self { clip: *clip, lost })
    }

    pub(crate) const fn command(&self) -> TimelineCommandDto {
        TimelineCommandDto::Unnest { clip: self.clip }
    }

    pub(crate) fn view<'a>(&self, language: Language) -> Element<'a, Answer> {
        let names = self.lost.iter().map(|group| group.name(language.into()));
        let names = names.collect::<Vec<_>>().join(", ");
        let question = language.pick(
            "Al desanidar, este clip pierde sus ajustes propios",
            "Unnesting drops the settings of this clip",
        );
        let answers = [
            (
                language.pick("Desanidar igualmente", "Unnest anyway"),
                Answer::Unnest,
            ),
            (language.pick("Cancelar", "Cancel"), Answer::Keep),
        ];
        let answers = answers.map(|(label, answer)| {
            let answer = button(text(label).size(12)).on_press(answer);
            answer.padding([4, 10]).style(style::quiet).into()
        });
        let line = row![
            text(format!("{question}: {names}.")).size(12).width(Fill),
            iced::widget::Row::with_children(answers).spacing(8),
        ];
        container(line.spacing(8).align_y(Center))
            .id(focus::DIALOG)
            .padding([6, 10])
            .style(style::notice)
            .into()
    }
}

pub(crate) const fn sequence_of(clip: &ClipDto) -> Option<Uuid> {
    match clip.kind {
        ClipKind::Nested { sequence, .. } => Some(sequence),
        _ => None,
    }
}

fn moment_inside(clip: &ClipDto, playhead: i64) -> i64 {
    let elapsed = (playhead - clip.start_ticks).clamp(0, clip.duration_ticks);
    clip.source_at(elapsed).unwrap_or_default()
}

impl Nested {
    pub(crate) fn sequence(&self) -> Option<Uuid> {
        self.levels.last().map(|level| level.sequence)
    }

    pub(crate) fn update(&mut self, whole: Arc<TimelineDto>) -> (Arc<TimelineDto>, Option<i64>) {
        let mut returned = None;
        while let Some(level) = self
            .levels
            .pop_if(|level| !whole.is_reachable(level.sequence))
        {
            returned = Some(level.playhead);
        }
        let shown = self.opened(&whole);
        self.whole = Some(whole);
        (shown, returned)
    }

    fn opened(&self, whole: &Arc<TimelineDto>) -> Arc<TimelineDto> {
        let opened = self.sequence().and_then(|own| whole.opened(own));
        opened.map_or_else(|| Arc::clone(whole), Arc::new)
    }

    pub(crate) fn enter(&mut self, clip: &ClipDto, playhead: i64) -> Option<i64> {
        let sequence = sequence_of(clip)?;
        self.levels.push(Level { sequence, playhead });
        Some(moment_inside(clip, playhead))
    }

    pub(crate) fn leave(&mut self) -> Option<i64> {
        self.levels.pop().map(|level| level.playhead)
    }

    pub(crate) fn shown(&self) -> Option<Arc<TimelineDto>> {
        self.whole.as_ref().map(|whole| self.opened(whole))
    }

    pub(crate) fn bar(&self, language: Language) -> Option<Element<'_, Message>> {
        let whole = self.whole.as_ref().filter(|_| !self.levels.is_empty())?;
        let path: Vec<_> = self
            .levels
            .iter()
            .map(|level| name(whole, level.sequence, language))
            .collect();
        let back = button(text(language.pick("← Volver", "← Go back")).size(12))
            .padding([4, 10])
            .style(style::chosen)
            .on_press(Message::NestedClosed);
        let path = format!(
            "{} {}",
            language.pick("Dentro de", "Inside"),
            path.join(" › ")
        );
        Some(
            row![back, text(path).size(13).width(Fill)]
                .spacing(10)
                .align_y(Center)
                .into(),
        )
    }
}

pub(crate) fn name(timeline: &TimelineDto, sequence: Uuid, language: Language) -> String {
    let number = timeline.nested_number(sequence);
    format!("{} {number}", language.pick("Anidado", "Nested"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::keys::Keys;
    use crate::menu::{Choice, Context, Menu};
    use crate::timeline::Spot;
    use crate::toolbox::Visible;
    use contracts::{
        ColorDto, LookDto, NestedDto, TICKS_PER_SECOND, TextStyleDto, TrackDto, TrackType,
        VolumeDto,
    };
    use iced_test::simulator;
    use std::collections::HashSet;

    pub(crate) fn clip(kind: ClipKind, start: i64, length: i64) -> ClipDto {
        ClipDto {
            id: Uuid::now_v7(),
            start_ticks: start * TICKS_PER_SECOND,
            duration_ticks: length * TICKS_PER_SECOND,
            kind,
            link_id: None,
            disabled: false,
            speed_percent: 100.0,
            look: LookDto::default(),
            color: ColorDto::default(),
            volume: VolumeDto::default(),
            transition: None,
            lut: None,
            mask: None,
            keyframes: Vec::new(),
            effects: Vec::new(),
            blend: contracts::BlendDto::Normal,
            details: contracts::ClipDetailsDto::default(),
            color_steps: Vec::new(),
            camera: contracts::CameraLogDto::None,
            graphic: contracts::GraphicDto::default(),
        }
    }

    fn track(clips: Vec<ClipDto>) -> TrackDto {
        TrackDto {
            id: Uuid::now_v7(),
            kind: TrackType::Video,
            name: "V1".into(),
            locked: false,
            muted: false,
            solo: false,
            hidden: false,
            gain_db: 0.0,
            effects: contracts::SoundEffectsDto::default(),
            clips,
        }
    }

    pub(crate) fn nested_timeline() -> TimelineDto {
        let sequence = Uuid::now_v7();
        let inner = clip(ClipKind::Adjustment, 0, 8);
        let kind = ClipKind::Nested {
            sequence,
            source_start_ticks: 2 * TICKS_PER_SECOND,
        };
        TimelineDto {
            project_id: Uuid::now_v7(),
            revision: 1,
            width: 1080,
            height: 1920,
            frame_ticks: TICKS_PER_SECOND / 30,
            duration_ticks: 14 * TICKS_PER_SECOND,
            tracks: vec![track(vec![clip(kind, 10, 4)])],
            can_undo: true,
            can_redo: false,
            markers: Vec::new(),
            text_style: TextStyleDto::default(),
            is_branded: true,
            has_brand_clips: false,
            missing_font: None,
            nested: vec![NestedDto {
                id: sequence,
                duration_ticks: 8 * TICKS_PER_SECOND,
                tracks: vec![track(vec![inner])],
                markers: Vec::new(),
            }],
        }
    }

    #[test]
    fn opening_shows_the_inside_at_the_same_moment_and_going_back_returns() {
        let whole = Arc::new(nested_timeline());
        let mut nested = Nested::default();
        nested.update(Arc::clone(&whole));
        assert!(nested.bar(Language::Spanish).is_none());
        let holder = &whole.tracks[0].clips[0];
        let playhead = 11 * TICKS_PER_SECOND;
        assert_eq!(nested.enter(holder, playhead), Some(3 * TICKS_PER_SECOND));
        let inside = nested.shown().unwrap();
        assert_eq!(inside.tracks, whole.nested[0].tracks);
        assert_eq!(inside.duration_ticks, 8 * TICKS_PER_SECOND);
        let mut screen = simulator(nested.bar(Language::Spanish).unwrap());
        screen.find("Dentro de Anidado 1").unwrap();
        screen.click("← Volver").unwrap();
        let sent: Vec<_> = screen.into_messages().collect();
        assert!(matches!(sent[..], [Message::NestedClosed]), "{sent:?}");
        assert_eq!(nested.leave(), Some(playhead));
        assert_eq!(nested.shown().unwrap().tracks, whole.tracks);
    }

    #[test]
    fn undoing_the_nesting_while_it_is_open_returns_to_the_edit() {
        let whole = nested_timeline();
        let mut nested = Nested::default();
        nested.update(Arc::new(whole.clone()));
        nested.enter(&whole.tracks[0].clips[0], 7);
        let before = TimelineDto {
            nested: Vec::new(),
            tracks: vec![track(Vec::new())],
            ..whole
        };
        let (shown, returned) = nested.update(Arc::new(before.clone()));
        assert_eq!(*shown, before);
        assert_eq!(returned, Some(7));
        assert_eq!(nested.sequence(), None);
    }

    #[test]
    fn the_menu_nests_opens_and_puts_back() {
        let timeline = nested_timeline();
        let holder = timeline.tracks[0].clips[0].id;
        let selection = HashSet::from([holder]);
        let context = Context {
            timeline: &timeline,
            selection: &selection,
            can_paste: false,
            has_brand: false,
            has_source: false,
            marked: None,
            keys: &Keys::default(),
            visible: &Visible::default(),
            language: Language::Spanish,
        };
        let spot = Spot::Clip {
            clip: holder,
            at: 0,
        };
        let pressed = |label: &str| {
            let menu = Menu {
                spot,
                at: iced::Point::ORIGIN,
            };
            let size = iced::Size::new(900.0, 1200.0);
            let page = iced::widget::space().width(Fill).height(Fill).into();
            let mut screen = iced_test::Simulator::with_size(
                iced::Settings::default(),
                size,
                menu.over(page, &context, size),
            );
            screen.click(label).unwrap();
            screen.into_messages().next().unwrap()
        };
        let Message::Chosen(Choice::Edit(commands)) = pressed("Anidar") else {
            panic!("nesting is an edit");
        };
        let clips = vec![holder];
        assert_eq!(commands, [TimelineCommandDto::Nest { clips }]);
        let Message::Chosen(Choice::Edit(commands)) = pressed("Desanidar") else {
            panic!("putting the clips back is an edit");
        };
        assert_eq!(commands, [TimelineCommandDto::Unnest { clip: holder }]);
        let opened = pressed("Abrir lo anidado");
        assert!(matches!(opened, Message::Chosen(Choice::Open(clip)) if clip == holder));
    }
}
