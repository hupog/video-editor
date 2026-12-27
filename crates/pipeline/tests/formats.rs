#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

mod common;

use common::{flashing_source, ms, request};
use domain::{
    AssetCatalog, CancelFlag, Canvas, Container, DnxHr, DynamicRange, EditCommand, Encoding,
    ExportRequest, FrameRate, MediaError, MediaKind, MediaProbe, ProRes, TimeRange, VideoCodec,
    VideoExporter, apply,
};
use media_io::{AudioFormat, Depth, Probe, VideoReader, read_audio};
use pipeline::GpuExporter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const SOUND: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 1,
};
const SMALL: Canvas = Canvas {
    width: 640,
    height: 360,
    frame_rate: FrameRate::FPS_30,
};

fn on_canvas(mut request: ExportRequest, canvas: Canvas) -> ExportRequest {
    let assets = request.assets.values();
    let known: AssetCatalog = assets.map(|asset| (asset.id, asset.facts())).collect();
    let change = [EditCommand::SetCanvas { canvas }];
    request.timeline = Arc::new(apply(&request.timeline, &change, &known).unwrap());
    request
}

fn as_file(
    source: &Path,
    output: PathBuf,
    (container, codec): (Container, VideoCodec),
    sample_rate: u32,
) -> ExportRequest {
    let mut request = on_canvas(request(source, output, &[(500, 2500)]), SMALL);
    request.encoding = Encoding {
        container,
        codec,
        video_bit_rate: 6_000_000,
        sample_rate,
        range: DynamicRange::Sdr,
    };
    request
}

fn export(request: &ExportRequest) {
    GpuExporter::default()
        .export(request, &CancelFlag::default(), &|_| {})
        .unwrap();
}

fn flash_and_beep(path: &Path) -> (i64, i64) {
    let mut reader = VideoReader::open(path).unwrap();
    let mut flash = None;
    while let Some(picture) = reader.next_picture().unwrap() {
        let at = picture.height() as usize / 2 * picture.stride(0) + picture.width() as usize;
        let level = match picture.depth {
            Depth::Eight => u16::from(picture.plane(0)[at]),
            Depth::Ten => {
                let bytes = [picture.plane(0)[at], picture.plane(0)[at + 1]];
                u16::from_le_bytes(bytes) / 4
            }
        };
        if level > 150 && flash.is_none() {
            flash = Some(picture.time.as_millis());
        }
    }
    let sound = read_audio(path, None, SOUND, &CancelFlag::default()).unwrap();
    let beep = sound.iter().position(|level| level.abs() > 0.05).unwrap();
    (flash.unwrap(), i64::try_from(beep).unwrap() / 48)
}

#[test]
fn every_codec_that_works_here_writes_a_file_that_opens_in_sync() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 3);
    let working = GpuExporter::default().codecs();
    println!("working codecs: {working:?}");
    for native in [
        VideoCodec::ProRes(ProRes::Proxy),
        VideoCodec::ProRes(ProRes::Lt),
        VideoCodec::ProRes(ProRes::Standard),
        VideoCodec::ProRes(ProRes::Hq),
        VideoCodec::ProRes(ProRes::FourFours),
        VideoCodec::DnxHr(DnxHr::Lb),
        VideoCodec::DnxHr(DnxHr::Sq),
        VideoCodec::DnxHr(DnxHr::Hq),
        VideoCodec::DnxHr(DnxHr::Hqx),
        VideoCodec::DnxHr(DnxHr::FourFours),
    ] {
        assert!(working.contains(&native), "{native:?}");
    }
    for (codec, number) in working.into_iter().zip(0..) {
        let is_light = matches!(
            codec,
            VideoCodec::H264 | VideoCodec::H265 | VideoCodec::H265TenBits
        );
        let (container, extension) = if is_light {
            (Container::Mp4, "mp4")
        } else {
            (Container::Mov, "mov")
        };
        let name = format!("{number}.{extension}");
        let output = std::env::var("VIDEO_EDITOR_FORMATS").map_or_else(
            |_| folder.path().join(&name),
            |keep| Path::new(&keep).join(&name),
        );
        export(&as_file(
            &source,
            output.clone(),
            (container, codec),
            48_000,
        ));
        let info = Probe.probe(&output).unwrap();
        assert_eq!((info.width, info.height), (640, 360), "{codec:?}");
        let length = (info.duration.unwrap() - ms(2000)).as_millis().abs();
        assert!(length <= 45, "{codec:?} lasts {length} ms more or less");
        let (flash, beep) = flash_and_beep(&output);
        assert!((flash - 500).abs() <= 40, "{codec:?} flash at {flash}");
        assert!((beep - 500).abs() <= 40, "{codec:?} beep at {beep}");
        let mut reader = VideoReader::open(&output).unwrap();
        let depth = reader.next_picture().unwrap().unwrap().depth;
        let is_shallow = matches!(
            codec,
            VideoCodec::H264
                | VideoCodec::H265
                | VideoCodec::DnxHr(DnxHr::Lb | DnxHr::Sq | DnxHr::Hq)
        );
        let expected = if is_shallow { Depth::Eight } else { Depth::Ten };
        assert_eq!(depth, expected, "{codec:?}");
    }
}

#[test]
fn sound_alone_keeps_its_place_at_every_sample_rate() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 3);
    for (container, name) in [
        (Container::Wav, "a.wav"),
        (Container::M4a, "a.m4a"),
        (Container::Mov, "a.mov"),
        (Container::Mp4, "a.mp4"),
    ] {
        for rate in [44_100, 48_000, 96_000] {
            let output = folder.path().join(format!("{rate}-{name}"));
            let codec = if container == Container::Mov {
                VideoCodec::ProRes(ProRes::Proxy)
            } else {
                VideoCodec::H264
            };
            export(&as_file(&source, output.clone(), (container, codec), rate));
            let info = Probe.probe(&output).unwrap();
            let alone = !container.has_picture();
            assert_eq!(info.kind == MediaKind::Audio, alone, "{rate} {name}");
            let length = (info.duration.unwrap() - ms(2000)).as_millis().abs();
            assert!(length <= 25, "{rate} {name}: {length} ms");
            let sound = read_audio(&output, None, SOUND, &CancelFlag::default()).unwrap();
            let beep = sound.iter().position(|level| level.abs() > 0.05).unwrap() / 48;
            assert!(beep.abs_diff(500) <= 5, "{rate} {name}: beep at {beep}");
        }
    }
}

#[test]
fn images_and_a_still_show_the_right_frames() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 3);
    let output = folder.path().join("shots");
    let kind = (Container::Images, VideoCodec::H264);
    let mut request = as_file(&source, output.clone(), kind, 48_000);
    request.range = TimeRange::new(ms(400), ms(700)).ok();
    export(&request);
    let mut names: Vec<_> = std::fs::read_dir(&output)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names.len(), 9);
    assert_eq!(
        (names[0].as_str(), names[8].as_str()),
        ("shots_000001.png", "shots_000009.png")
    );
    let level = |path: &Path| {
        let mut reader = VideoReader::open(path).unwrap();
        let picture = reader.next_picture().unwrap().unwrap();
        assert_eq!((picture.width(), picture.height()), (640, 360));
        picture.plane(0)[picture.stride(0) * 180 + 320]
    };
    let lit: Vec<_> = names
        .iter()
        .map(|name| level(&output.join(name)) > 150)
        .collect();
    assert_eq!(
        lit,
        [false, false, false, true, true, true, false, false, false]
    );
    let still = folder.path().join("still.png");
    let kind = (Container::Image, VideoCodec::H264);
    let mut request = as_file(&source, still.clone(), kind, 48_000);
    request.range = TimeRange::new(ms(533), ms(567)).ok();
    export(&request);
    assert!(level(&still) > 150);
}

#[test]
fn a_part_of_the_timeline_matches_the_same_part_of_the_whole() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 3);
    let output = folder.path().join("part.mov");
    let kind = (Container::Mov, VideoCodec::ProRes(ProRes::Standard));
    let mut request = as_file(&source, output.clone(), kind, 48_000);
    request.range = TimeRange::new(ms(1300), ms(1800)).ok();
    export(&request);
    let length = Probe.probe(&output).unwrap().duration.unwrap();
    assert!((length - ms(500)).as_millis().abs() <= 5, "{length:?}");
    let (flash, beep) = flash_and_beep(&output);
    assert!(
        (flash - 200).abs() <= 34 && (beep - 200).abs() <= 34,
        "{flash} {beep}"
    );
}

#[test]
fn every_frame_rate_and_4k_are_written_as_asked_and_stay_in_sync() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 3);
    for (num, den) in [
        (24_000, 1001),
        (24, 1),
        (25, 1),
        (30_000, 1001),
        (50, 1),
        (60_000, 1001),
        (60, 1),
    ] {
        let output = folder.path().join(format!("{num}.mp4"));
        let rate = FrameRate::new(num, den).unwrap();
        let kind = (Container::Mp4, VideoCodec::H264);
        let made = as_file(&source, output.clone(), kind, 48_000);
        export(&on_canvas(
            made,
            Canvas {
                frame_rate: rate,
                ..SMALL
            },
        ));
        let info = Probe.probe(&output).unwrap();
        assert_eq!(info.frame_rate, Some(rate));
        let (flash, beep) = flash_and_beep(&output);
        assert!((flash - beep).abs() <= 42, "{num}: {flash} {beep}");
    }
    let output = folder.path().join("4k.mp4");
    let made = as_file(
        &source,
        output.clone(),
        (Container::Mp4, VideoCodec::H264),
        48_000,
    );
    let mut made = on_canvas(made, SMALL.with_size(3840, 2160));
    made.range = TimeRange::new(ms(0), ms(200)).ok();
    export(&made);
    let info = Probe.probe(&output).unwrap();
    assert_eq!((info.width, info.height), (3840, 2160));
}

#[test]
fn a_cancelled_master_and_a_cancelled_folder_leave_nothing() {
    let folder = TempDir::new().unwrap();
    let source = flashing_source(folder.path(), 3);
    for (container, name) in [(Container::Images, "shots"), (Container::Mov, "a.mov")] {
        let codec = VideoCodec::ProRes(ProRes::Hq);
        let output = folder.path().join(name);
        let request = as_file(&source, output, (container, codec), 48_000);
        let cancel = CancelFlag::default();
        let stop = |value: f32| {
            if value > 0.3 {
                cancel.cancel();
            }
        };
        let result = GpuExporter::default().export(&request, &cancel, &stop);
        assert!(matches!(result, Err(MediaError::Cancelled)));
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}
