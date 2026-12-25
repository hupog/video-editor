use crate::editor::Message;
use crate::texts::Language;
use iced::widget::image::{self, Handle};
use iced::widget::{column, row, text};
use iced::{Element, Fill};
use video_surface::{SAMPLE_SIDE, SurfaceSample};

const SIDE: usize = 128;
const GLOW: u8 = 28;

#[derive(Default)]
pub(crate) struct Scopes {
    shown: Option<(u64, [Handle; 2])>,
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

fn measured(rgba: &[u8]) -> [Plot; 2] {
    let (mut waveform, mut vectors) = (Plot::new(), Plot::new());
    for quarter in 0..=4 {
        waveform.guide((0..SIDE).map(|x| (x, quarter * (SIDE - 1) / 4)));
    }
    vectors.guide((0..SIDE).flat_map(|step| [(step, SIDE / 2), (SIDE / 2, step)]));
    for (index, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let [red, green, blue] =
            [pixel[0], pixel[1], pixel[2]].map(|value| f32::from(value) / 255.0);
        let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        waveform.add(index % SIDE, cell(1.0 - light), [GLOW / 2, GLOW, GLOW / 2]);
        let across = 0.5 + (blue - light) / 1.8556;
        let up = 0.5 - (red - light) / 1.5748;
        let tint = [pixel[0], pixel[1], pixel[2]].map(|value| value / 8 + 6);
        vectors.add(cell(across), cell(up), tint);
    }
    [waveform, vectors]
}

impl Scopes {
    pub(crate) fn update(&mut self, sample: &SurfaceSample) {
        let known = self.shown.as_ref().map(|(sequence, _)| *sequence);
        if known != Some(sample.sequence) {
            self.shown = Some((sample.sequence, measured(&sample.rgba).map(Plot::handle)));
        }
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        let Some((_, [waveform, vectors])) = &self.shown else {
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
        row![
            plot(language.pick("Luz", "Light"), waveform),
            plot(language.pick("Color", "Color"), vectors),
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
        let [white, gray] = plain([255, 255, 255, 255]);
        assert_eq!(brightest(&white).1, 0);
        let center = brightest(&gray);
        assert!(center.0.abs_diff(63) <= 1 && center.1.abs_diff(63) <= 1);
        let [_, red] = plain([255, 0, 0, 255]);
        assert!(brightest(&red).1 < 5);
    }
}
