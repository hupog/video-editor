#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

mod common;

use common::{ms, request};
use domain::{
    CancelFlag, Container, EditCommand, MediaProbe, TimeRange, VideoCodec, VideoExporter,
};
use media_io::{ColorMatrix, Depth, Probe, Transfer, VideoReader};
use pipeline::GpuExporter;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const BARS: &str = "smptehdbars=size=640x360:rate=25:duration=1";
const PATCHES: [(u32, u32); 6] = [
    (60, 60),
    (160, 60),
    (240, 60),
    (320, 60),
    (400, 60),
    (560, 60),
];
const SDR: [&str; 6] = [
    "-colorspace",
    "bt709",
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
];

fn program() -> PathBuf {
    let folder = std::env::var("FFMPEG_DIR").unwrap();
    let name = format!("ffmpeg{}", std::env::consts::EXE_SUFFIX);
    Path::new(&folder).join("bin").join(name)
}

fn made(output: &Path, input: &str, options: &[&str]) -> bool {
    let done = Command::new(program())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            input,
        ])
        .args(options)
        .arg(output)
        .status()
        .unwrap();
    done.success()
}

fn shown(source: &Path, folder: &Path) -> Vec<[u8; 3]> {
    let output = folder.join("shown.png");
    let mut request = request(source, output.clone(), &[(0, 1000)]);
    let known = request.assets.values();
    let known = known.map(|asset| (asset.id, asset.facts())).collect();
    let canvas = request.timeline.canvas().with_size(640, 360);
    let small = [EditCommand::SetCanvas { canvas }];
    request.timeline = Arc::new(domain::apply(&request.timeline, &small, &known).unwrap());
    request.encoding.container = Container::Image;
    request.encoding.codec = VideoCodec::H264;
    request.range = TimeRange::new(ms(500), ms(533)).ok();
    GpuExporter::default()
        .export(&request, &CancelFlag::default(), &|_| {})
        .unwrap();
    let mut reader = VideoReader::open(&output).unwrap();
    reader.next_picture().unwrap();
    let picture = reader.upright_within(640).unwrap().unwrap();
    std::fs::remove_file(&output).unwrap();
    PATCHES
        .iter()
        .map(|(x, y)| {
            let at = (y * picture.width + x) as usize * 4;
            [picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2]]
        })
        .collect()
}

fn distance(a: &[[u8; 3]], b: &[[u8; 3]]) -> u8 {
    let pairs = a.iter().flatten().zip(b.iter().flatten());
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

#[test]
fn camera_and_master_files_show_the_same_colors_as_a_plain_one() {
    let folder = TempDir::new().unwrap();
    let plain = folder.path().join("plain.mkv");
    let lossless = [&["-c:v", "ffv1", "-pix_fmt", "yuv444p"][..], &SDR].concat();
    assert!(made(&plain, BARS, &lossless));
    let expected = shown(&plain, folder.path());
    let kinds: [(&str, &[&str], Depth); 9] = [
        (
            "proxy.mov",
            &["-c:v", "prores_ks", "-profile:v", "proxy"],
            Depth::Ten,
        ),
        (
            "hq.mov",
            &["-c:v", "prores_ks", "-profile:v", "hq"],
            Depth::Ten,
        ),
        (
            "4444.mov",
            &[
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4444",
                "-pix_fmt",
                "yuva444p10le",
            ],
            Depth::Ten,
        ),
        (
            "hq-dnxhr.mov",
            &[
                "-c:v",
                "dnxhd",
                "-profile:v",
                "dnxhr_hq",
                "-pix_fmt",
                "yuv422p",
            ],
            Depth::Eight,
        ),
        (
            "hqx-dnxhr.mov",
            &[
                "-c:v",
                "dnxhd",
                "-profile:v",
                "dnxhr_hqx",
                "-pix_fmt",
                "yuv422p10le",
            ],
            Depth::Ten,
        ),
        (
            "444-dnxhr.mxf",
            &[
                "-c:v",
                "dnxhd",
                "-profile:v",
                "dnxhr_444",
                "-pix_fmt",
                "yuv444p10le",
            ],
            Depth::Ten,
        ),
        (
            "main.mp4",
            &["-c:v", "libkvazaar", "-pix_fmt", "yuv420p"],
            Depth::Eight,
        ),
        (
            "main10.mp4",
            &["-c:v", "hevc_nvenc", "-pix_fmt", "p010le", "-b:v", "20M"],
            Depth::Ten,
        ),
        (
            "422-10.mkv",
            &["-c:v", "ffv1", "-pix_fmt", "yuv422p10le"],
            Depth::Ten,
        ),
    ];
    for (name, options, depth) in kinds {
        let path = folder.path().join(name);
        if !made(&path, BARS, &[options, &SDR].concat()) {
            assert_eq!(name, "main10.mp4", "{name} could not be made");
            println!("this computer cannot write {name}");
            continue;
        }
        let mut reader = VideoReader::open(&path).unwrap();
        let picture = reader.next_picture().unwrap().unwrap();
        assert_eq!(picture.depth, depth, "{name}");
        assert_eq!(picture.matrix, ColorMatrix::Bt709, "{name}");
        drop(reader);
        let found = shown(&path, folder.path());
        let worst = distance(&found, &expected);
        println!("{name}: {worst}");
        assert!(worst <= 6, "{name}: {worst} {found:?} {expected:?}");
    }
}

#[test]
fn white_of_an_hlg_and_a_pq_file_looks_the_same_and_is_not_washed_out() {
    let folder = TempDir::new().unwrap();
    let mut whites = Vec::new();
    for (name, curve, transfer, level) in [
        ("hlg", "arib-std-b67", Transfer::Hlg, 721),
        ("pq", "smpte2084", Transfer::Pq, 573),
    ] {
        let gray = format!(
            "color=black:size=640x360:rate=25:duration=1,format=yuv422p10le,geq=lum={level}:cb=512:cr=512"
        );
        for (kind, options) in [
            ("prores.mov", &["-c:v", "prores_ks", "-profile:v", "hq"][..]),
            (
                "hevc.mp4",
                &["-c:v", "hevc_nvenc", "-pix_fmt", "p010le", "-b:v", "20M"],
            ),
        ] {
            let path = folder.path().join(format!("{name}-{kind}"));
            let tags = [
                "-colorspace",
                "bt2020nc",
                "-color_primaries",
                "bt2020",
                "-color_trc",
                curve,
            ];
            if !made(&path, &gray, &[options, &tags].concat()) {
                assert_eq!(kind, "hevc.mp4");
                continue;
            }
            assert!(Probe.probe(&path).unwrap().is_hdr, "{name} {kind}");
            let mut reader = VideoReader::open(&path).unwrap();
            let picture = reader.next_picture().unwrap().unwrap();
            let read = (picture.transfer, picture.matrix, picture.depth);
            assert_eq!(read, (transfer, ColorMatrix::Bt2020, Depth::Ten));
            drop(reader);
            let [red, green, blue] = shown(&path, folder.path())[0];
            println!("{name} {kind}: {red} {green} {blue}");
            assert!(red.abs_diff(green) <= 3 && blue.abs_diff(green) <= 3);
            whites.push(green);
        }
    }
    let (low, high) = (whites.iter().min().unwrap(), whites.iter().max().unwrap());
    assert!(*low >= 170 && high - low <= 25, "{whites:?}");
}

#[test]
fn a_variable_frame_rate_shows_each_picture_at_its_moment() {
    let folder = TempDir::new().unwrap();
    let flash = "color=black:size=640x360:rate=60:duration=3,drawbox=color=white:t=fill:enable='between(t,1,1.095)+between(t,2,2.095)',select='if(between(t,0.9,1.3),1,not(mod(n,7)))+eq(n,120)+eq(n,126)'";
    for (name, options) in [
        ("a.mp4", &["-c:v", "libkvazaar"][..]),
        ("a.mov", &["-c:v", "prores_ks"]),
        ("a.mkv", &["-c:v", "ffv1"]),
    ] {
        let path = folder.path().join(name);
        let changing = [&["-fps_mode", "vfr"][..], options].concat();
        assert!(made(&path, flash, &changing), "{name}");
        let mut reader = VideoReader::open(&path).unwrap();
        for (moment, is_lit) in [
            (900, false),
            (1010, true),
            (1080, true),
            (1150, false),
            (1950, false),
            (2040, true),
            (2300, false),
            (1050, true),
        ] {
            let picture = reader.picture_at(ms(moment)).unwrap().unwrap();
            let bytes = usize::from(picture.depth == Depth::Ten) + 1;
            let at = picture.stride(0) * 180 + 320 * bytes + bytes - 1;
            let level = u16::from(picture.plane(0)[at]);
            let level = if bytes == 2 { level * 64 } else { level };
            assert_eq!(level > 120, is_lit, "{name} at {moment}: {level}");
        }
    }
}
