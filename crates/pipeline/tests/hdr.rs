#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

mod common;

use common::{flashing_source, ms, request};
use domain::{
    AssetCatalog, CancelFlag, Canvas, ColorStep, Container, DynamicRange, EditCommand, Effect,
    EffectKind, Encoding, ExportRequest, FrameRate, ProRes, VideoCodec, VideoExporter, apply,
};
use media_io::{ColorMatrix, Depth, Mp4Writer, Transfer, VideoFormat, VideoReader};
use pipeline::GpuExporter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const SIZE: (u32, u32) = (640, 360);
const BARS: [u16; 8] = [64, 180, 300, 420, 540, 640, 700, 720];
const MASTER: (Container, VideoCodec) = (Container::Mov, VideoCodec::ProRes(ProRes::Hq));
const DELIVERY: (Container, VideoCodec) = (Container::Mp4, VideoCodec::H265TenBits);

fn encoding((container, codec): (Container, VideoCodec), range: DynamicRange) -> Encoding {
    Encoding {
        container,
        codec,
        video_bit_rate: 20_000_000,
        sample_rate: 48_000,
        range,
    }
}

fn bars(folder: &Path, range: DynamicRange) -> PathBuf {
    let path = folder.join(format!("{range:?}-bars.mov"));
    let format = VideoFormat {
        width: SIZE.0,
        height: SIZE.1,
        frame_rate: FrameRate::FPS_30,
        encoding: encoding(MASTER, range),
    };
    let mut writer = Mp4Writer::create(&path, format).unwrap();
    let row = (0..640).map(|x| [BARS[x / 80], 512, 512, 1023]);
    let pixels: Vec<_> = std::iter::repeat_n(row, 360).flatten().collect();
    for _ in 0..15 {
        writer.write_master(&pixels).unwrap();
        writer.write_audio(&[[0.0; 2]; 1600]).unwrap();
    }
    writer.finish().unwrap();
    path
}

fn wanted(
    source: &Path,
    name: &str,
    kind: (Container, VideoCodec),
    range: DynamicRange,
) -> ExportRequest {
    let kept = std::env::var("VIDEO_EDITOR_FORMATS").map(PathBuf::from);
    let folder = kept.unwrap_or_else(|_| source.parent().unwrap().to_owned());
    let mut made = request(source, folder.join(name), &[(0, 400)]);
    let canvas = Canvas {
        width: SIZE.0,
        height: SIZE.1,
        frame_rate: FrameRate::FPS_30,
    };
    change(&mut made, &[EditCommand::SetCanvas { canvas }]);
    made.encoding = encoding(kind, range);
    made
}

fn change(request: &mut ExportRequest, commands: &[EditCommand]) {
    let assets = request.assets.values();
    let known: AssetCatalog = assets.map(|asset| (asset.id, asset.facts())).collect();
    request.timeline = Arc::new(apply(&request.timeline, commands, &known).unwrap());
}

fn export(request: &ExportRequest) {
    GpuExporter::default()
        .export(request, &CancelFlag::default(), &|_| {})
        .unwrap();
}

fn shown(path: &Path) -> (Transfer, ColorMatrix, Depth, [u16; 8]) {
    let mut reader = VideoReader::open(path).unwrap();
    let picture = reader.picture_at(ms(200)).unwrap().unwrap();
    let start = picture.stride(0) * 180;
    let level = |bar: usize| {
        let at = bar * 80 + 40;
        match picture.depth {
            Depth::Eight => u16::from(picture.plane(0)[start + at]) * 4,
            Depth::Ten => {
                let at = start + at * 2;
                u16::from_le_bytes([picture.plane(0)[at], picture.plane(0)[at + 1]])
            }
        }
    };
    let levels = std::array::from_fn(level);
    (picture.transfer, picture.matrix, picture.depth, levels)
}

fn is_near(actual: [u16; 8], expected: [u16; 8], limit: u16) -> bool {
    let mut pairs = actual.iter().zip(expected);
    pairs.all(|(a, b)| a.abs_diff(b) <= limit)
}

fn has(path: &Path, words: &[&[u8]]) -> bool {
    let file = std::fs::read(path).unwrap();
    let mut words = words.iter();
    words.all(|word| file.windows(word.len()).any(|found| found == *word))
}

#[test]
fn hdr_files_keep_the_levels_and_say_how_to_show_them() {
    let folder = TempDir::new().unwrap();
    let can_deliver = GpuExporter::default().codecs().contains(&DELIVERY.1);
    println!("10-bit H.265 works here: {can_deliver}");
    let four = (Container::Mov, VideoCodec::ProRes(ProRes::FourFours));
    let mut kinds = vec![(MASTER, "hq.mov"), (four, "4444.mov")];
    kinds.extend(can_deliver.then_some((DELIVERY, "h265.mp4")));
    for (range, transfer) in [
        (DynamicRange::Hlg, Transfer::Hlg),
        (DynamicRange::Pq, Transfer::Pq),
    ] {
        let source = bars(folder.path(), range);
        for (kind, name) in &kinds {
            let request = wanted(&source, &format!("{range:?}-{name}"), *kind, range);
            export(&request);
            let (curve, matrix, depth, levels) = shown(&request.output);
            assert_eq!(
                (curve, matrix, depth),
                (transfer, ColorMatrix::Bt2020, Depth::Ten),
                "{range:?} {name}"
            );
            assert!(is_near(levels, BARS, 4), "{range:?} {name}: {levels:?}");
            let is_pq = range == DynamicRange::Pq;
            assert_eq!(has(&request.output, &[b"mdcv", b"clli"]), is_pq);
        }
    }
}

#[test]
fn normal_video_goes_to_hdr_and_hdr_video_goes_to_normal() {
    let folder = TempDir::new().unwrap();
    let normal = flashing_source(folder.path(), 1);
    let request = wanted(&normal, "up.mov", MASTER, DynamicRange::Pq);
    export(&request);
    let mut reader = VideoReader::open(&request.output).unwrap();
    let picture = reader.picture_at(ms(0)).unwrap().unwrap();
    let white = u16::from_le_bytes([picture.plane(0)[4000], picture.plane(0)[4001]]);
    assert!(white.abs_diff(573) <= 4, "{white}");

    let hdr = bars(folder.path(), DynamicRange::Hlg);
    let request = wanted(&hdr, "down.mov", MASTER, DynamicRange::Sdr);
    export(&request);
    let (curve, matrix, depth, levels) = shown(&request.output);
    let normal = (Transfer::Sdr, ColorMatrix::Bt709, Depth::Ten);
    assert_eq!((curve, matrix, depth), normal);
    assert!(
        levels.is_sorted() && levels[7] < 940 && levels[7] > 800,
        "{levels:?}"
    );
}

#[test]
fn an_effect_and_a_color_step_work_in_an_hdr_file() {
    let folder = TempDir::new().unwrap();
    let source = bars(folder.path(), DynamicRange::Hlg);
    let mut request = wanted(&source, "worked.mov", MASTER, DynamicRange::Hlg);
    let clip = request.timeline.tracks()[0].clips[0].id;
    let step = ColorStep {
        saturation: 0.9,
        ..ColorStep::default()
    };
    change(
        &mut request,
        &[
            EditCommand::SetEffects {
                clip,
                effects: vec![Effect::new(EffectKind::Mirror)],
            },
            EditCommand::SetColorSteps {
                clip,
                steps: vec![step],
            },
        ],
    );
    export(&request);
    let (curve, _, _, levels) = shown(&request.output);
    assert_eq!(curve, Transfer::Hlg);
    let mut mirrored = BARS;
    for bar in 0..4 {
        mirrored[7 - bar] = BARS[bar];
    }
    assert!(is_near(levels, mirrored, 5), "{levels:?}");
}
