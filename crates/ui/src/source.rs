use crate::editor::Message;
use crate::focus::{button, slider};
use crate::style;
use crate::texts::Language;
use crate::timeline::clock;
use contracts::{AssetDto, PlaceMode, TICKS_PER_SECOND, TimelineCommandDto};
use iced::widget::{column, row, text};
use iced::{Center, Element, Fill};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    In,
    Out,
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) asset: Uuid,
    pub(crate) duration: i64,
    pub(crate) position: i64,
    start: Option<i64>,
    end: Option<i64>,
}

impl Source {
    pub(crate) fn new(asset: &AssetDto, still: i64) -> Self {
        Self {
            asset: asset.id,
            duration: asset.duration_ticks.unwrap_or(still),
            position: 0,
            start: None,
            end: None,
        }
    }

    pub(crate) fn mark(&mut self, mark: Mark) {
        match mark {
            Mark::In => {
                self.start = Some(self.position).filter(|at| *at < self.duration);
                self.end = self.end.filter(|end| *end > self.position);
            }
            Mark::Out => {
                self.end = Some(self.position).filter(|at| *at > 0);
                self.start = self.start.filter(|start| *start < self.position);
            }
            Mark::Clear => (self.start, self.end) = (None, None),
        }
    }

    pub(crate) fn range(&self) -> (i64, i64) {
        let start = self.start.unwrap_or(0);
        (start, self.end.unwrap_or(self.duration) - start)
    }

    pub(crate) fn place(&self, at_ticks: i64, mode: PlaceMode) -> TimelineCommandDto {
        let (source_start_ticks, duration_ticks) = self.range();
        TimelineCommandDto::PlaceAsset {
            asset: self.asset,
            source_start_ticks,
            duration_ticks,
            track: None,
            at_ticks,
            mode,
        }
    }

    pub(crate) fn controls(&self, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let mark = |label, value: Option<i64>, mark| {
            button(text(value.map_or_else(|| String::from(label), clock)).size(12))
                .padding([4, 10])
                .style(style::toggle(value.is_some()))
                .on_press(Message::Marked(mark))
        };
        let place = |label, mode| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::quiet)
                .on_press(Message::PlaceSource(mode))
        };
        let (_, length) = self.range();
        column![
            slider(
                0.0..=seconds(self.duration).max(0.1),
                seconds(self.position),
                Message::SourceScrubbed
            )
            .step(0.01_f64),
            row![
                mark(pick("Entrada (I)", "In (I)"), self.start, Mark::In),
                mark(pick("Salida (O)", "Out (O)"), self.end, Mark::Out),
                button(text(pick("Quitar", "Clear")).size(12))
                    .padding([4, 10])
                    .style(style::quiet)
                    .on_press_maybe(
                        (self.start.is_some() || self.end.is_some())
                            .then_some(Message::Marked(Mark::Clear))
                    ),
                text(format!("{} {}", pick("Tramo", "Range"), clock(length)))
                    .size(12)
                    .style(style::muted),
                place(pick("Insertar (,)", "Insert (,)"), PlaceMode::Insert),
                place(
                    pick("Sobrescribir (.)", "Overwrite (.)"),
                    PlaceMode::Overwrite
                ),
            ]
            .spacing(6)
            .align_y(Center)
            .wrap()
            .vertical_spacing(6),
        ]
        .width(Fill)
        .spacing(8)
        .into()
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "media lengths stay far below the limit"
)]
fn seconds(ticks: i64) -> f64 {
    ticks as f64 / TICKS_PER_SECOND as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> Source {
        Source {
            asset: Uuid::nil(),
            duration: 100,
            position: 0,
            start: None,
            end: None,
        }
    }

    fn mark_at(source: &mut Source, position: i64, mark: Mark) {
        source.position = position;
        source.mark(mark);
    }

    #[test]
    fn only_the_marked_part_is_placed() {
        let mut source = source();
        assert_eq!(source.range(), (0, 100));
        mark_at(&mut source, 20, Mark::In);
        assert_eq!(source.range(), (20, 80));
        mark_at(&mut source, 60, Mark::Out);
        assert!(matches!(
            source.place(7, PlaceMode::Insert),
            TimelineCommandDto::PlaceAsset {
                source_start_ticks: 20,
                duration_ticks: 40,
                at_ticks: 7,
                ..
            }
        ));
        source.mark(Mark::Clear);
        assert_eq!(source.range(), (0, 100));
    }

    #[test]
    fn marks_never_leave_an_empty_range() {
        let mut source = source();
        mark_at(&mut source, 60, Mark::Out);
        mark_at(&mut source, 80, Mark::In);
        assert_eq!(source.range(), (80, 20));
        mark_at(&mut source, 80, Mark::Out);
        assert_eq!(source.range(), (0, 80));
        mark_at(&mut source, 100, Mark::In);
        assert_eq!(source.range(), (0, 80 + 20));
        mark_at(&mut source, 0, Mark::Out);
        assert_eq!(source.range(), (0, 100));
    }
}
