#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "picture sizes are small positive integers and shades go from 0 to 255"
)]

use domain::{Shape, ShapeKind, TextBox, TextShadow};

pub(crate) const LARGEST_SIDE: usize = 8192;
const EDGE: usize = 1;
const SHAFT: f32 = 0.36;
const BLUR_PASSES: usize = 3;

pub(crate) struct Sheet {
    pub(crate) columns: usize,
    pub(crate) pixels: Vec<[u8; 4]>,
}

fn part(value: u8, amount: u8) -> u8 {
    u8::try_from(u16::from(value) * u16::from(amount) / 255).unwrap_or(u8::MAX)
}

fn shade(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn tinted(color: [u8; 3], amount: u8) -> [u8; 4] {
    let [red, green, blue] = color.map(|value| part(value, amount));
    [red, green, blue, amount]
}

fn over(top: [u8; 4], below: [u8; 4]) -> [u8; 4] {
    let rest = 255 - top[3];
    std::array::from_fn(|index| top[index].saturating_add(part(below[index], rest)))
}

impl Sheet {
    fn rows(&self) -> usize {
        self.pixels.len() / self.columns.max(1)
    }

    pub(crate) fn outlined(mut self, color: [u8; 3], radius: usize) -> Self {
        let border = self.thickened(radius);
        for (pixel, border) in self.pixels.iter_mut().zip(border) {
            let [red, green, blue, amount] = *pixel;
            let alpha = border.max(amount);
            let around = color.map(|value| part(value, alpha - amount));
            let fill = [red, green, blue].map(|value| part(value, amount));
            *pixel = [
                fill[0].saturating_add(around[0]),
                fill[1].saturating_add(around[1]),
                fill[2].saturating_add(around[2]),
                alpha,
            ];
        }
        self
    }

    fn edges(&self) -> Vec<Vec<(usize, u8)>> {
        let (columns, rows) = (self.columns, self.rows());
        let amount = |column: usize, row: usize| self.pixels[row * columns + column][3];
        let is_edge = |column: usize, row: usize| {
            let own = amount(column, row);
            let is_inside = column > 0
                && row > 0
                && column + 1 < columns
                && row + 1 < rows
                && amount(column - 1, row) >= own
                && amount(column + 1, row) >= own
                && amount(column, row - 1) >= own
                && amount(column, row + 1) >= own;
            own > 0 && !is_inside
        };
        (0..rows)
            .map(|row| {
                (0..columns)
                    .filter(|column| is_edge(*column, row))
                    .map(|column| (column, amount(column, row)))
                    .collect()
            })
            .collect()
    }

    fn thickened(&self, radius: usize) -> Vec<u8> {
        let (columns, rows) = (self.columns, self.rows());
        let mut border = vec![0_u8; self.pixels.len()];
        let edges = self.edges();
        for down in 0..=radius * 2 {
            let distance = down.abs_diff(radius);
            let reach = (radius * radius - distance * distance).isqrt();
            for (row, edge) in edges.iter().enumerate() {
                let Some(target) = (row + down).checked_sub(radius).filter(|row| *row < rows)
                else {
                    continue;
                };
                for &(column, amount) in edge {
                    let from = target * columns + column.saturating_sub(reach);
                    let to = target * columns + (column + reach + 1).min(columns);
                    for value in &mut border[from..to] {
                        *value = (*value).max(amount);
                    }
                }
            }
        }
        border
    }

    pub(crate) fn shaded(mut self, shadow: &TextShadow, size: f32) -> Self {
        let (sin, cos) = shadow.angle.to_radians().sin_cos();
        let distance = shadow.distance * size;
        let moved = (
            (distance * cos).round() as isize,
            (distance * sin).round() as isize,
        );
        let mut dark: Vec<u8> = self.pixels.iter().map(|pixel| pixel[3]).collect();
        let radius = blur_radius(shadow, size);
        for _ in 0..BLUR_PASSES {
            blur(&mut dark, self.columns, radius);
        }
        let (columns, rows) = (self.columns, self.rows());
        let at = |column: usize, row: usize| {
            let column = column
                .checked_add_signed(-moved.0)
                .filter(|x| *x < columns)?;
            let row = row.checked_add_signed(-moved.1).filter(|y| *y < rows)?;
            Some(dark[row * columns + column])
        };
        let strength = shade(shadow.opacity);
        for (index, pixel) in self.pixels.iter_mut().enumerate() {
            let amount = at(index % columns, index / columns).unwrap_or(0);
            *pixel = over(*pixel, tinted(shadow.color, part(amount, strength)));
        }
        self
    }

    pub(crate) fn boxed(
        mut self,
        area: ([f32; 2], [f32; 2]),
        backdrop: &TextBox,
        size: f32,
    ) -> Self {
        let padding = backdrop.padding * size;
        let half = area.1.map(|side| side / 2.0 + padding);
        let center = [0, 1].map(|axis| area.0[axis] + area.1[axis] / 2.0);
        let radius = backdrop.roundness * half[0].min(half[1]);
        let strength = shade(backdrop.opacity);
        for (index, pixel) in self.pixels.iter_mut().enumerate() {
            let (column, row) = (index % self.columns, index / self.columns);
            let place = [
                column as f32 + 0.5 - center[0],
                row as f32 + 0.5 - center[1],
            ];
            let amount = part(shade(0.5 - rounded_box(place, half, radius)), strength);
            *pixel = over(*pixel, tinted(backdrop.color, amount));
        }
        self
    }

    pub(crate) fn cropped(self, from: usize, to: usize) -> Self {
        let rows = self.pixels.chunks_exact(self.columns.max(1));
        Self {
            columns: to - from,
            pixels: rows.flat_map(|row| &row[from..to]).copied().collect(),
        }
    }

    pub(crate) fn bytes(self) -> Vec<u8> {
        self.pixels.into_flattened()
    }
}

fn blur_radius(shadow: &TextShadow, size: f32) -> usize {
    (shadow.blur * size / BLUR_PASSES as f32).round() as usize
}

pub(crate) fn shadow_reach(shadow: &TextShadow, size: f32) -> usize {
    (shadow.distance * size).ceil() as usize + blur_radius(shadow, size) * BLUR_PASSES
}

fn blur(values: &mut Vec<u8>, columns: usize, radius: usize) {
    if radius == 0 || columns == 0 {
        return;
    }
    let rows = values.len() / columns;
    let across = averaged(values, (columns, 1), (rows, columns), radius);
    *values = averaged(&across, (rows, columns), (columns, 1), radius);
}

fn averaged(
    values: &[u8],
    (length, step): (usize, usize),
    (lines, line_step): (usize, usize),
    radius: usize,
) -> Vec<u8> {
    let mut result = vec![0; values.len()];
    let width = (radius * 2 + 1) as u32;
    for line in 0..lines {
        let place = |index: usize| line * line_step + index * step;
        let mut sum: u32 = (0..radius.min(length))
            .map(|index| u32::from(values[place(index)]))
            .sum();
        for index in 0..length {
            if index + radius < length {
                sum += u32::from(values[place(index + radius)]);
            }
            if index > radius {
                sum -= u32::from(values[place(index - radius - 1)]);
            }
            result[place(index)] = u8::try_from(sum / width).unwrap_or(u8::MAX);
        }
    }
    result
}

fn rounded_box(place: [f32; 2], half: [f32; 2], radius: f32) -> f32 {
    let away = [0, 1].map(|axis| place[axis].abs() - half[axis] + radius);
    away[0].max(0.0).hypot(away[1].max(0.0)) + away[0].max(away[1]).min(0.0) - radius
}

fn ellipse(place: [f32; 2], half: [f32; 2]) -> f32 {
    let near = (place[0] / half[0]).hypot(place[1] / half[1]);
    let slope = (place[0] / (half[0] * half[0])).hypot(place[1] / (half[1] * half[1]));
    if slope <= f32::EPSILON {
        return -half[0].min(half[1]);
    }
    near * (near - 1.0) / slope
}

fn arrow(half: [f32; 2]) -> [[f32; 2]; 7] {
    let [end, top] = half;
    let neck = end - (top * 2.0).min(end * 1.2);
    let shaft = top * SHAFT;
    [
        [-end, -shaft],
        [neck, -shaft],
        [neck, -top],
        [end, 0.0],
        [neck, top],
        [neck, shaft],
        [-end, shaft],
    ]
}

fn polygon(place: [f32; 2], corners: &[[f32; 2]]) -> f32 {
    let mut nearest = f32::INFINITY;
    let mut inside = false;
    let before = corners.iter().cycle().skip(corners.len().max(1) - 1);
    for ([x, y], [last_x, last_y]) in corners.iter().zip(before) {
        let edge = [last_x - x, last_y - y];
        let from = [place[0] - x, place[1] - y];
        let along = (from[0] * edge[0] + from[1] * edge[1]) / edge[0].hypot(edge[1]).powi(2);
        let along = along.clamp(0.0, 1.0);
        nearest = nearest.min((from[0] - edge[0] * along).hypot(from[1] - edge[1] * along));
        if (*y > place[1]) != (*last_y > place[1])
            && place[0] < (last_x - x) * (place[1] - y) / (last_y - y) + x
        {
            inside = !inside;
        }
    }
    if inside { -nearest } else { nearest }
}

pub(crate) fn drawn_shape(shape: &Shape, canvas: (u32, u32)) -> Sheet {
    let short = canvas.0.min(canvas.1) as f32;
    let largest = |side: u32| ((side as usize * 2).min(LARGEST_SIDE) - EDGE * 2) as f32;
    let width = (shape.width * short).clamp(1.0, largest(canvas.0));
    let height = (shape.height * short).clamp(1.0, largest(canvas.1));
    let (columns, rows) = (
        width.ceil() as usize + EDGE * 2,
        height.ceil() as usize + EDGE * 2,
    );
    let half = [width / 2.0, height / 2.0];
    let radius = shape.roundness * half[0].min(half[1]);
    let corners = arrow(half);
    let distance = |place| match shape.kind {
        ShapeKind::Rectangle | ShapeKind::Line => rounded_box(place, half, radius),
        ShapeKind::Ellipse => ellipse(place, half),
        ShapeKind::Arrow => polygon(place, &corners),
    };
    let thickness = shape.outline.map_or(0.0, |outline| outline.width * short);
    let painted = |index: usize| {
        let (column, row) = (index % columns, index / columns);
        let place = [
            column as f32 + 0.5 - columns as f32 / 2.0,
            row as f32 + 0.5 - rows as f32 / 2.0,
        ];
        let away = distance(place);
        let inner = shape
            .fill
            .map_or([0; 4], |color| tinted(color, shade(0.5 - away - thickness)));
        let Some(outline) = shape.outline.filter(|_| thickness > 0.0) else {
            return inner;
        };
        let ring = shade(0.5 - away).saturating_sub(shade(0.5 - away - thickness));
        let ring = tinted(outline.color, ring);
        std::array::from_fn(|index| inner[index].saturating_add(ring[index]))
    };
    Sheet {
        columns,
        pixels: (0..columns * rows).map(painted).collect(),
    }
}

pub(crate) fn filled_to(pixels: &[u8], columns: usize, progress: f32) -> Vec<u8> {
    let shown = (progress * columns as f32).round() as usize * 4;
    let mut result = pixels.to_vec();
    for row in result.chunks_exact_mut((columns * 4).max(4)) {
        let from = shown.min(row.len());
        row[from..].fill(0);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_covers_the_same_as_when_every_point_is_spread() {
        const SIDE: usize = 60;
        let mut seed = 7_u32;
        let pixels: Vec<_> = (0..SIDE * SIDE)
            .map(|index| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let (column, row) = (index % SIDE, index / SIDE);
                let is_solid = (15..40).contains(&column) && (20..45).contains(&row);
                let noise = seed.to_be_bytes()[0];
                let alpha = if is_solid {
                    255
                } else {
                    noise.saturating_sub(235) * 9
                };
                [alpha; 4]
            })
            .collect();
        for radius in [1, 4, 11] {
            let spread = |index: usize| {
                let (column, row) = (index % SIDE, index / SIDE);
                let near = pixels.iter().enumerate().filter(|(other, _)| {
                    let across = (other % SIDE).abs_diff(column);
                    let down = (other / SIDE).abs_diff(row);
                    across * across + down * down <= radius * radius
                });
                near.map(|(_, pixel)| pixel[3]).max().unwrap_or(0)
            };
            let sheet = Sheet {
                columns: SIDE,
                pixels: pixels.clone(),
            };
            let outlined = sheet.outlined([0; 3], radius);
            let alphas = outlined.pixels.iter().map(|pixel| pixel[3]);
            assert!(alphas.eq((0..SIDE * SIDE).map(spread)), "{radius}");
        }
    }
}
