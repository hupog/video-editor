use crate::style::{self, Colors};
use crate::texts::Language;
use contracts::LevelsDto;
use iced::widget::canvas::{self, Canvas, Frame, Geometry};
use iced::widget::{Row, container, text};
use iced::{Center, Element, Point, Rectangle, Renderer, Size, Theme, mouse};
use std::time::Instant;
use uuid::Uuid;

const LOWEST_DB: f32 = -60.0;
const LOUD_DB: f32 = -9.0;
const FALL_DB_PER_SECOND: f32 = 24.0;
pub(crate) const BAR: f32 = 3.0;
const WIDTH: f32 = 110.0;
const WARNING_WIDTH: f32 = 62.0;

type Peak = [f32; 2];

#[derive(Debug, Default)]
pub(crate) struct Meters {
    shown: LevelsDto,
    measured: Option<Instant>,
}

fn fallen(before: Peak, now: Peak, keeps: f32) -> Peak {
    [0, 1].map(|side| now[side].max(before[side] * keeps))
}

fn decibels(peak: f32) -> f32 {
    20.0 * peak.max(1e-6).log10()
}

fn filled(peak: f32) -> f32 {
    (1.0 - decibels(peak) / LOWEST_DB).clamp(0.0, 1.0)
}

pub(crate) fn paint(frame: &mut Frame, colors: &Colors, area: Rectangle, peak: Peak) {
    let mut top = area.y;
    for level in peak {
        let size = |width: f32| Size::new(width.max(0.0), BAR);
        frame.fill_rectangle(Point::new(area.x, top), size(area.width), colors.raised);
        let color = if level >= 1.0 {
            colors.danger
        } else if decibels(level) >= LOUD_DB {
            colors.warning
        } else {
            colors.good
        };
        let width = area.width * filled(level);
        frame.fill_rectangle(Point::new(area.x, top), size(width), color);
        top += BAR + 1.0;
    }
}

impl Meters {
    pub(crate) fn update(&mut self, mut levels: LevelsDto, playing: bool) {
        self.fall(&mut levels, playing, Instant::now());
        self.shown = levels;
    }

    fn fall(&mut self, levels: &mut LevelsDto, playing: bool, now: Instant) {
        let before = self.measured.replace(now).filter(|_| playing);
        let Some(before) = before else {
            return;
        };
        let elapsed = now.saturating_duration_since(before).as_secs_f32();
        let keeps = 10_f32.powf(-FALL_DB_PER_SECOND * elapsed / 20.0);
        levels.master = fallen(self.shown.master, levels.master, keeps);
        for (id, peak) in &mut levels.tracks {
            *peak = fallen(self.of(*id), *peak, keeps);
        }
    }

    pub(crate) fn of(&self, track: Uuid) -> Peak {
        let mut tracks = self.shown.tracks.iter();
        tracks
            .find(|(id, _)| *id == track)
            .map_or([0.0; 2], |(_, peak)| *peak)
    }

    pub(crate) fn master<'a, Message: 'a>(&self, language: Language) -> Element<'a, Message> {
        let bars = Canvas::new(Master(self.shown.master))
            .width(WIDTH)
            .height(2.0 * BAR + 1.0);
        let warning = self.shown.overloaded.then(|| {
            let label = language.pick("SATURA", "OVERLOAD");
            text(label).size(10).style(style::danger)
        });
        Row::new()
            .push(text("dB").size(11).style(style::muted))
            .push(bars)
            .push(container(warning.unwrap_or_else(|| text("").size(10))).width(WARNING_WIDTH))
            .spacing(6)
            .align_y(Center)
            .into()
    }
}

struct Master(Peak);

impl<Message> canvas::Program<Message> for Master {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let area = Rectangle::with_size(bounds.size());
        paint(&mut frame, style::colors(theme), area, self.0);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::Simulator;
    use std::time::Duration;

    fn levels(master: f32, overloaded: bool) -> LevelsDto {
        LevelsDto {
            tracks: vec![(Uuid::nil(), [master, 0.0])],
            master: [master; 2],
            overloaded,
        }
    }

    #[test]
    fn a_meter_rises_at_once_falls_slowly_and_empties_when_paused() {
        let mut meters = Meters::default();
        let start = Instant::now();
        let mut hear = |level, playing, seconds| {
            let mut heard = levels(level, false);
            let now = start + Duration::from_secs(seconds);
            meters.fall(&mut heard, playing, now);
            meters.shown = heard;
            meters.of(Uuid::nil())[0]
        };
        assert!((hear(0.5, true, 0) - 0.5).abs() < 1e-6);
        let after = hear(0.0, true, 1);
        assert!((decibels(after) - decibels(0.5) + FALL_DB_PER_SECOND).abs() < 0.01);
        assert!((hear(0.9, true, 2) - 0.9).abs() < 1e-6);
        assert!(hear(0.0, false, 2) <= 0.0);
    }

    #[test]
    fn the_scale_goes_from_sixty_below_to_full() {
        assert!(filled(0.0) <= 0.0 && filled(0.000_9) <= 0.0);
        assert!((filled(0.031_622_8) - 0.5).abs() < 0.01);
        assert!(filled(1.0) >= 1.0 && filled(4.0) >= 1.0);
    }

    #[test]
    fn the_total_says_when_it_overloads() {
        let mut meters = Meters::default();
        let warns = |meters: &Meters| {
            let shown: Element<'_, ()> = meters.master(Language::Spanish);
            Simulator::new(shown).find("SATURA").is_ok()
        };
        meters.update(levels(0.7, false), true);
        assert!(!warns(&meters));
        meters.update(levels(1.2, true), true);
        assert!(warns(&meters));
        meters.update(levels(0.0, true), false);
        assert!(warns(&meters));
    }
}
