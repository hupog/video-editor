use domain::{ClipId, ColorAdjust, Fit};
use render::{
    Compositor, Drawing, Matrix, Nv12Frame, Pixels, Planes, SampleDepth, TransferCurve,
    headless_gpu,
};

const CANVAS: (u32, u32) = (64, 128);
const SOURCE: usize = 64;

struct Source {
    planes: [Vec<u8>; 3],
    bytes: usize,
}

impl Source {
    fn eight(luma: impl Fn(usize, usize) -> u8, blue: u8, red: u8) -> Self {
        let chroma = SOURCE * SOURCE / 4;
        Self {
            planes: [
                (0..SOURCE * SOURCE)
                    .map(|index| luma(index % SOURCE, index / SOURCE))
                    .collect(),
                vec![blue; chroma],
                vec![red; chroma],
            ],
            bytes: 1,
        }
    }

    fn ten(luma: u16) -> Self {
        let fill = |value: u16, count: usize| value.to_le_bytes().repeat(count);
        let chroma = SOURCE * SOURCE / 4;
        Self {
            planes: [
                fill(luma, SOURCE * SOURCE),
                fill(512, chroma),
                fill(512, chroma),
            ],
            bytes: 2,
        }
    }

    fn drawing(&self, transfer: TransferCurve, rotation_degrees: i32) -> Drawing<'_> {
        Drawing {
            clip: ClipId::generate(),
            pixels: Pixels::Video(Planes {
                size: (64, 64),
                data: [&self.planes[0], &self.planes[1], &self.planes[2]],
                strides: [SOURCE, SOURCE / 2, SOURCE / 2].map(|stride| stride * self.bytes),
                depth: if self.bytes == 2 {
                    SampleDepth::Ten
                } else {
                    SampleDepth::Eight
                },
                matrix: if transfer == TransferCurve::Sdr {
                    Matrix::Bt709
                } else {
                    Matrix::Bt2020
                },
                transfer,
                full_range: false,
                rotation_degrees,
                version: 0,
            }),
            fit: Fit::Contain,
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
            color: ColorAdjust::default(),
        }
    }
}

fn luma(frame: &Nv12Frame, x: usize, y: usize) -> u8 {
    frame.luma[y * frame.stride + x]
}

fn close(actual: u8, expected: u8) -> bool {
    actual.abs_diff(expected) <= 2
}

#[test]
fn frames_keep_color_position_rotation_and_brightness() {
    let mut compositor = Compositor::new(headless_gpu().unwrap(), CANVAS);

    let plain = Source::eight(|_, _| 120, 100, 160);
    let frame = compositor
        .render(&[plain.drawing(TransferCurve::Sdr, 0)])
        .unwrap();
    assert!(close(luma(&frame, 32, 64), 120));
    assert!(close(luma(&frame, 32, 10), 16));
    let center = 32 * frame.stride + 32;
    assert!(close(frame.chroma[center], 100) && close(frame.chroma[center + 1], 160));

    let top_left = Source::eight(|x, y| if x < 32 && y < 32 { 200 } else { 40 }, 128, 128);
    for (rotation, bright) in [
        (0, (16, 48)),
        (90, (48, 48)),
        (180, (48, 80)),
        (270, (16, 80)),
    ] {
        let frame = compositor
            .render(&[top_left.drawing(TransferCurve::Sdr, rotation)])
            .unwrap();
        for corner in [(16, 48), (48, 48), (48, 80), (16, 80)] {
            let expected = if corner == bright { 200 } else { 40 };
            let actual = luma(&frame, corner.0, corner.1);
            assert!(
                close(actual, expected),
                "{rotation} degrees at {corner:?}: {actual}"
            );
        }
    }

    let mut half = plain.drawing(TransferCurve::Sdr, 0);
    half.opacity = 0.0;
    assert!(close(
        luma(&compositor.render(&[half]).unwrap(), 32, 64),
        16
    ));

    let mut last = 0;
    for level in [64, 300, 500, 721, 940] {
        let gray = Source::ten(level);
        let frame = compositor
            .render(&[gray.drawing(TransferCurve::Hlg, 0)])
            .unwrap();
        let shown = luma(&frame, 32, 64);
        assert!(shown > last, "level {level} gives {shown} after {last}");
        last = shown;
    }
    assert!((200..=235).contains(&last), "HDR white gives {last}");
}
