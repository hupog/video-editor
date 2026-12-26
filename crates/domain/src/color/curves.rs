use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const MAX_POINTS: usize = 16;
const NEAREST: f32 = 0.001;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ColorCurves {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub light: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub red: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub green: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blue: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hue_hue: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hue_saturation: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hue_light: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saturation_saturation: Vec<[f32; 2]>,
}

impl ColorCurves {
    pub fn tones(&self) -> [&Vec<[f32; 2]>; 4] {
        [&self.red, &self.green, &self.blue, &self.light]
    }

    pub fn changes(&self) -> [&Vec<[f32; 2]>; 4] {
        [
            &self.hue_hue,
            &self.hue_saturation,
            &self.hue_light,
            &self.saturation_saturation,
        ]
    }

    pub fn is_flat(&self) -> bool {
        let mut every = self.tones().into_iter().chain(self.changes());
        every.all(Vec::is_empty)
    }

    pub(super) fn is_valid(&self) -> bool {
        let is_line = |points: &Vec<[f32; 2]>, lowest: f32| {
            points.len() <= MAX_POINTS
                && points
                    .iter()
                    .all(|[x, y]| (0.0..=1.0).contains(x) && (lowest..=1.0).contains(y))
                && points
                    .windows(2)
                    .all(|pair| pair[1][0] - pair[0][0] >= NEAREST / 2.0)
        };
        self.tones().into_iter().all(|line| is_line(line, 0.0))
            && self.changes().into_iter().all(|line| is_line(line, -1.0))
    }

    pub fn level(points: &[[f32; 2]], x: f32) -> f32 {
        if points.is_empty() {
            return x;
        }
        let first = (points[0][0] > 0.0).then_some([0.0, 0.0]);
        let last = (points[points.len() - 1][0] < 1.0).then_some([1.0, 1.0]);
        let whole: Vec<_> = first
            .into_iter()
            .chain(points.iter().copied())
            .chain(last)
            .collect();
        curve_value(&whole, x).clamp(0.0, 1.0)
    }

    pub fn change(points: &[[f32; 2]], x: f32) -> f32 {
        curve_value(points, x).clamp(-1.0, 1.0)
    }

    pub fn around(points: &[[f32; 2]], hue: f32) -> f32 {
        if points.is_empty() {
            return 0.0;
        }
        let turn = |by: f32| points.iter().map(move |[x, y]| [x + by, *y]);
        let whole: Vec<_> = turn(-1.0).chain(turn(0.0)).chain(turn(1.0)).collect();
        curve_value(&whole, hue).clamp(-1.0, 1.0)
    }
}

pub fn curve_value(points: &[[f32; 2]], x: f32) -> f32 {
    let next = points.partition_point(|point| point[0] <= x);
    let (Some(before), Some(after)) = (next.checked_sub(1), points.get(next)) else {
        let edge = if next == 0 {
            points.first()
        } else {
            points.last()
        };
        return edge.map_or(0.0, |point| point[1]);
    };
    let slope = |index: usize| {
        let ([x0, y0], [x1, y1]) = (points[index], points[index + 1]);
        (y1 - y0) / (x1 - x0)
    };
    let tangent = |index: usize| {
        if index == 0 {
            return slope(0);
        }
        if index + 1 == points.len() {
            return slope(index - 1);
        }
        let (left, right) = (slope(index - 1), slope(index));
        if left * right <= 0.0 {
            0.0
        } else {
            2.0 * left * right / (left + right)
        }
    };
    let [x0, y0] = points[before];
    let width = after[0] - x0;
    let step = (x - x0) / width;
    let rest = 1.0 - step;
    let weights = [
        rest * rest * (1.0 + 2.0 * step),
        rest * rest * step * width,
        step * step * (3.0 - 2.0 * step),
        -step * step * rest * width,
    ];
    weights[0] * y0
        + weights[1] * tangent(before)
        + weights[2] * after[1]
        + weights[3] * tangent(before + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_rising_curve_never_goes_down_or_leaves_its_points(
            steps in proptest::collection::vec((0.01_f32..1.0, 0.0_f32..1.0), 2..12),
            x in 0.0_f32..1.0,
            by in 0.0_f32..0.5,
        ) {
            let total = |part: fn(&(f32, f32)) -> f32| steps.iter().map(part).sum::<f32>().max(1.0);
            let (width, height) = (total(|step| step.0), total(|step| step.1));
            let points: Vec<_> = steps
                .iter()
                .scan([0.0, 0.0], |at, step| {
                    at[0] += step.0 / width;
                    at[1] += step.1 / height;
                    Some(*at)
                })
                .collect();
            let (low, high) = (curve_value(&points, x), curve_value(&points, x + by));
            prop_assert!(high >= low - 1e-3, "{low} {high}");
            let last = points[points.len() - 1][1];
            prop_assert!(low >= points[0][1] - 1e-3 && high <= last + 1e-3);
        }
    }

    #[test]
    fn curves_pass_through_their_points_and_empty_ones_change_nothing() {
        let points = [[0.25, 0.1], [0.5, 0.6], [0.75, 0.8]];
        for [x, y] in points {
            assert!((ColorCurves::level(&points, x) - y).abs() < 1e-5);
        }
        assert!(ColorCurves::level(&points, 0.0).abs() < 1e-6);
        assert!((ColorCurves::level(&points, 1.0) - 1.0).abs() < 1e-6);
        for x in [0.0, 0.3, 1.0] {
            assert!((ColorCurves::level(&[], x) - x).abs() < 1e-6);
            assert!(ColorCurves::around(&[], x).abs() < 1e-6);
            assert!(ColorCurves::change(&[], x).abs() < 1e-6);
        }
    }

    #[test]
    fn a_curve_by_hue_has_no_seam_at_red() {
        let points = [[0.05, 0.8], [0.4, 0.0], [0.9, 0.2]];
        let (end, start) = (
            ColorCurves::around(&points, 1.0),
            ColorCurves::around(&points, 0.0),
        );
        assert!((end - start).abs() < 1e-4 && start > 0.2);
    }
}
