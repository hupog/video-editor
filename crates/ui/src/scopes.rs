use crate::editor::Message;
use crate::texts::Language;
use iced::widget::image::{self, Handle};
use iced::widget::{column, row, text};
use iced::{Element, Fill};
use video_surface::{SAMPLE_SIDE, SurfaceSample};

const SIDE: usize = 128;
const GLOW: u8 = 28;
const THIRD: usize = SIDE / 3;
const SKIN: [f32; 2] = [-0.545, 0.839];

#[derive(Default)]
pub(crate) struct Scopes {
    shown: Option<(u64, [Handle; 4])>,
}

struct Plot(Vec<u8>);

impl Plot {
    fn new() -> Self {
        Self([12, 13, 16, 255].repeat(SIDE * SIDE))
    }

    fn add(&mut self, x: usize, y: usize, tint: [u8; 3]) {
        let start = (y.min(SIDE - 1) * SIDE + x.min(SIDE - 1)) * 4;
        for (value, tint) in self.0[start..start + 3].iter_mut().zip(tint) {
            *value = value.saturating_add(tint);
        }
    }

    fn guide(&mut self, points: impl Iterator<Item = (usize, usize)>) {
        for (x, y) in points {
            self.add(x, y, [40, 42, 48]);
        }
    }

    fn handle(self) -> Handle {
        Handle::from_rgba(SAMPLE_SIDE, SAMPLE_SIDE, self.0)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "levels are kept inside the plot"
)]
fn cell(value: f32) -> usize {
    (value.clamp(0.0, 1.0) * 127.0) as usize
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the counts are small and the bars stay inside the plot"
)]
fn histogram(counts: &[[u32; SIDE]; 3]) -> Plot {
    let mut plot = Plot::new();
    let inner = counts.iter().flat_map(|own| &own[1..SIDE - 1]);
    let most = inner.copied().max().unwrap_or(1).max(1) as f32;
    let tints = [[150, 30, 30], [30, 130, 40], [40, 60, 170]];
    for (own, tint) in counts.iter().zip(tints) {
        for (x, count) in own.iter().enumerate() {
            let share = (*count as f32 / most).sqrt().min(1.0);
            let height = (share * (SIDE - 1) as f32).round() as usize;
            for y in 0..height {
                plot.add(x, SIDE - 1 - y, tint);
            }
        }
    }
    plot
}

fn measured(rgba: &[u8]) -> [Plot; 4] {
    let [mut waveform, mut vectors, mut parade] = [(); 3].map(|()| Plot::new());
    let mut counts = [[0_u32; SIDE]; 3];
    for quarter in 0..=4 {
        let level = quarter * (SIDE - 1) / 4;
        waveform.guide((0..SIDE).map(|x| (x, level)));
        parade.guide((0..SIDE).map(|x| (x, level)));
    }
    vectors.guide((0..=45_u8).map(|step| {
        let away = f32::from(step) / 100.0;
        (cell(0.5 + SKIN[0] * away), cell(0.5 - SKIN[1] * away))
    }));
    vectors.guide((0..SIDE).flat_map(|step| [(step, SIDE / 2), (SIDE / 2, step)]));
    for (index, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let [red, green, blue] =
            [pixel[0], pixel[1], pixel[2]].map(|value| f32::from(value) / 255.0);
        let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        waveform.add(index % SIDE, cell(1.0 - light), [GLOW / 2, GLOW, GLOW / 2]);
        for (channel, value) in pixel[..3].iter().enumerate() {
            let mut tint = [GLOW / 4; 3];
            tint[channel] = GLOW * 2;
            let x = channel * THIRD + index % SIDE / 3;
            parade.add(x, cell(1.0 - f32::from(*value) / 255.0), tint);
            counts[channel][usize::from(value / 2)] += 1;
        }
        let across = 0.5 + (blue - light) / 1.8556;
        let up = 0.5 - (red - light) / 1.5748;
        let tint = [pixel[0], pixel[1], pixel[2]].map(|value| value / 8 + 6);
        vectors.add(cell(across), cell(up), tint);
    }
    [waveform, parade, vectors, histogram(&counts)]
}

impl Scopes {
    pub(crate) fn update(&mut self, sample: &SurfaceSample) {
        let known = self.shown.as_ref().map(|(sequence, _)| *sequence);
        if known != Some(sample.sequence) {
            self.shown = Some((sample.sequence, measured(&sample.rgba).map(Plot::handle)));
        }
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        let Some((_, [waveform, parade, vectors, histogram])) = &self.shown else {
            return text(language.pick("Midiendo…", "Measuring…"))
                .size(12)
                .into();
        };
        let plot = |label, handle: &Handle| {
            column![
                image::Image::new(handle.clone()).width(Fill),
                text(label).size(11),
            ]
            .spacing(4)
        };
        column![
            row![
                plot(language.pick("Forma de onda", "Waveform"), waveform),
                plot(language.pick("Rojo, verde y azul", "RGB parade"), parade),
            ]
            .spacing(8),
            row![
                plot(
                    language.pick("Color y línea de la piel", "Vectorscope, skin line"),
                    vectors
                ),
                plot(language.pick("Histograma", "Histogram"), histogram),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brightest(plot: &Plot) -> (usize, usize) {
        let sums = plot
            .0
            .chunks(4)
            .map(|pixel| pixel[..3].iter().copied().map(u32::from).sum::<u32>());
        let (index, _) = sums.enumerate().max_by_key(|(_, sum)| *sum).unwrap();
        (index % SIDE, index / SIDE)
    }

    #[test]
    fn bright_pictures_are_drawn_high_and_red_ones_up() {
        let plain = |color: [u8; 4]| measured(&color.repeat(SIDE * SIDE));
        let [white, _, gray, _] = plain([255, 255, 255, 255]);
        assert_eq!(brightest(&white).1, 0);
        let center = brightest(&gray);
        assert!(center.0.abs_diff(63) <= 1 && center.1.abs_diff(63) <= 1);
        let [_, parade, red, histogram] = plain([255, 0, 0, 255]);
        assert!(brightest(&red).1 < 5);
        let (x, y) = brightest(&parade);
        assert!(x < THIRD && y == 0 || x >= THIRD && y == SIDE - 1);
        assert!(brightest(&histogram).0 >= SIDE - 2 || brightest(&histogram).0 == 0);
    }
}
