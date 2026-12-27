const LEVELS: usize = 4;
const SMALLEST: usize = 16;

#[derive(Clone, Debug)]
pub(super) struct Level {
    pub(super) width: usize,
    pub(super) height: usize,
    values: Vec<f32>,
}

impl Level {
    pub(super) fn at(&self, x: usize, y: usize) -> f32 {
        self.values[y * self.width + x]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "places are kept inside a small picture"
    )]
    pub(super) fn between(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let (column, row) = (x as usize, y as usize);
        let (right, below) = (
            (column + 1).min(self.width - 1),
            (row + 1).min(self.height - 1),
        );
        let (across, down) = (x - column as f32, y - row as f32);
        let above = self.at(column, row) * (1.0 - across) + self.at(right, row) * across;
        let under = self.at(column, below) * (1.0 - across) + self.at(right, below) * across;
        above * (1.0 - down) + under * down
    }

    fn halved(&self) -> Self {
        let (width, height) = (self.width / 2, self.height / 2);
        let mut values = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (left, top) = (x * 2, y * 2);
                let sum = self.at(left, top)
                    + self.at(left + 1, top)
                    + self.at(left, top + 1)
                    + self.at(left + 1, top + 1);
                values.push(sum / 4.0);
            }
        }
        Self {
            width,
            height,
            values,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Grey {
    pub(super) levels: Vec<Level>,
}

impl Grey {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a sum of a few hundred bytes is exact"
    )]
    pub(super) fn reduced(luma: &[u8], stride: usize, size: (usize, usize), factor: usize) -> Self {
        let (width, height) = ((size.0 / factor).max(1), (size.1 / factor).max(1));
        let mut values = vec![0.0_f32; width * height];
        let mut sums = vec![0_u32; width];
        let share = 1.0 / (factor * factor) as f32;
        let rows: Vec<&[u8]> = luma.chunks(stride.max(1)).collect();
        for (own, group) in values.chunks_exact_mut(width).zip(rows.chunks(factor)) {
            sums.fill(0);
            for row in group {
                for (sum, part) in sums.iter_mut().zip(row.chunks_exact(factor)) {
                    *sum += part.iter().map(|value| u32::from(*value)).sum::<u32>();
                }
            }
            for (value, sum) in own.iter_mut().zip(&sums) {
                *value = *sum as f32 * share;
            }
        }
        let mut levels = vec![Level {
            width,
            height,
            values,
        }];
        while let Some(last) = levels.last()
            && levels.len() < LEVELS
            && last.width.min(last.height) >= 2 * SMALLEST
        {
            levels.push(last.halved());
        }
        Self { levels }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "reduced pictures have a few hundred pixels"
    )]
    pub(super) fn size(&self) -> [f32; 2] {
        [self.levels[0].width as f32, self.levels[0].height as f32]
    }
}
