use std::io::Read;

const LARGEST_FILE: u64 = 64 << 20;
const SIZES: std::ops::RangeInclusive<usize> = 2..=65;

#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub size: usize,
    pub colors: Vec<[f32; 3]>,
}

fn numbers(line: &str) -> Option<[f32; 3]> {
    let mut parts = line.split_whitespace().map(str::parse::<f32>);
    let color = [
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ];
    let complete = parts.next().is_none() && color.iter().all(|value| value.is_finite());
    complete.then_some(color)
}

impl Cube {
    pub fn read(source: impl Read) -> Option<Self> {
        let mut content = String::new();
        let mut limited = source.take(LARGEST_FILE + 1);
        let size = limited.read_to_string(&mut content).ok()?;
        let is_small = u64::try_from(size).is_ok_and(|size| size <= LARGEST_FILE);
        is_small.then(|| Self::parse(&content)).flatten()
    }

    pub fn parse(content: &str) -> Option<Self> {
        let mut size = None;
        let mut low = [0.0; 3];
        let mut high = [1.0; 3];
        let mut colors = Vec::new();
        for line in content.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("LUT_3D_SIZE") {
                size = value.trim().parse().ok();
            } else if let Some(value) = line.strip_prefix("DOMAIN_MIN") {
                low = numbers(value)?;
            } else if let Some(value) = line.strip_prefix("DOMAIN_MAX") {
                high = numbers(value)?;
            } else if line
                .starts_with(|first: char| first.is_ascii_digit() || "-+.".contains(first))
            {
                colors.push(numbers(line)?);
            }
        }
        let size = size.filter(|size| SIZES.contains(size))?;
        let near = |values: [f32; 3], wanted: f32| {
            values
                .iter()
                .all(|value| (value - wanted).abs() < f32::EPSILON)
        };
        let usual = near(low, 0.0) && near(high, 1.0);
        (usual && colors.len() == size * size * size).then_some(Self { size, colors })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "# made by hand\nTITLE \"x\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1.0 1.0 1e0\n";

    #[test]
    fn a_complete_cube_is_read() {
        let cube = Cube::parse(SMALL).unwrap();
        assert_eq!(cube.size, 2);
        assert_eq!(cube.colors[1], [1.0, 0.0, 0.0]);
        assert_eq!(cube.colors[7], [1.0, 1.0, 1.0]);
    }

    #[test]
    fn incomplete_or_unusual_files_are_refused() {
        for content in [
            "",
            "hello",
            &SMALL.replace("1 0 1\n", ""),
            &SMALL.replace("1 0 1", "1 NaN 1"),
            &SMALL.replace("LUT_3D_SIZE 2", "LUT_3D_SIZE 900"),
            &SMALL.replace("LUT_3D_SIZE", "LUT_1D_SIZE"),
            &format!("DOMAIN_MAX 2 2 2\n{SMALL}"),
        ] {
            assert!(Cube::parse(content).is_none(), "{content}");
        }
    }

    #[test]
    fn a_file_without_end_is_refused_without_reading_it_whole() {
        assert!(Cube::read(SMALL.as_bytes()).is_some());
        let endless = SMALL.as_bytes().chain(std::io::repeat(b'\n'));
        assert!(Cube::read(endless).is_none());
    }
}
