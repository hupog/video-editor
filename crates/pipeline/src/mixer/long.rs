use super::*;
use crate::exporter::GpuExporter;
use crate::exporter::common::ms;
use domain::{
    AssetCatalog, Canvas, Clip, ClipId, EditCommand, Encoding, ExportRequest, FrameRate,
    MediaProbe, Placement, SequenceId, Speed, TrackId, TrackKind, VideoExporter, apply,
};
use media_io::{Mp4Writer, Nv12, Probe, VideoFormat};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const MINUTES: i64 = 10;
const SIZE: (usize, usize) = (320, 180);

fn recording(folder: &Path) -> Asset {
    let path = folder.join("long.mp4");
    let format = VideoFormat {
        width: 320,
        height: 180,
        frame_rate: FrameRate::FPS_30,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(&path, format).unwrap();
    let (luma, chroma) = (vec![90; SIZE.0 * SIZE.1], vec![128; SIZE.0 * SIZE.1 / 2]);
    let mut seed = 1_u32;
    for frame in 0..MINUTES * 60 * 30 {
        let picture = Nv12 {
            luma: &luma,
            chroma: &chroma,
            stride: SIZE.0,
        };
        writer.write_video(&picture).unwrap();
        let level = if frame % 90 < 50 { 0.4 } else { 0.002 };
        let sound: Vec<_> = (0..1600)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let value = f32::from(u16::try_from(seed >> 16).unwrap()) / 32_768.0 - 1.0;
                [value * level; 2]
            })
            .collect();
        writer.write_audio(&sound).unwrap();
    }
    writer.finish().unwrap();
    Asset {
        id: AssetId::generate(),
        content_hash: "long".into(),
        info: Probe.probe(&path).unwrap(),
        path,
    }
}

fn talk_with_music(asset: &Asset, hours: i64) -> Timeline {
    let mut commands = Vec::new();
    for (row, duck_db) in [(0, 0.0), (1, 12.0)] {
        let track = TrackId::generate();
        commands.push(EditCommand::AddTrack {
            id: track,
            kind: TrackKind::Audio,
            name: "sound".into(),
            index: usize::MAX,
        });
        let length = (MINUTES - 1) * 60_000;
        let clips = (0..=hours * 3_600_000 / length).map(|index| {
            let start = index * length;
            let content = Content::Asset {
                asset_id: asset.id,
                source_start: ms(index * 1000 + row * 17_000),
                speed: Speed::NORMAL,
            };
            let left = (hours * 3_600_000 - start).min(length);
            let mut clip = Clip::new(ClipId::generate(), ms(start), ms(left), content);
            clip.sound.duck_db = duck_db;
            (track, clip)
        });
        commands.push(EditCommand::AddClips {
            clips: clips
                .filter(|(_, clip)| clip.duration > TimeCode::ZERO)
                .collect(),
            placement: Placement::Strict,
        });
    }
    let base = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    apply(
        &base,
        &commands,
        &AssetCatalog::from([(asset.id, asset.facts())]),
    )
    .unwrap()
}

fn hours() -> i64 {
    std::env::var("VIDEO_EDITOR_TEST_HOURS").map_or(1, |hours| hours.parse().unwrap())
}

#[test]
#[ignore = "measures memory and time; VIDEO_EDITOR_TEST_HOURS sets the length"]
fn the_sound_of_a_long_timeline() {
    let hours = hours();
    let folder = tempfile::TempDir::new().unwrap();
    let asset = recording(folder.path());
    let timeline = talk_with_music(&asset, hours);
    let assets = HashMap::from([(asset.id, asset)]);
    let cancel = CancelFlag::default();
    let scene = Scene {
        timeline: &timeline,
        assets: &assets,
        unreadable: Unreadable::Silence,
        cancel: &cancel,
        metered: false,
    };
    for block in [0, 5000, 14_000] {
        let started = Instant::now();
        let mut mixer = Mixer::starting(scene, block);
        mixer.next_block().unwrap().unwrap();
        println!(
            "{hours} h heard from block {block} in {:?}",
            started.elapsed()
        );
    }
    let mix = |gain: Option<f32>| {
        let started = Instant::now();
        let mut meter = audio::LoudnessMeter::default();
        let mut mixer = Mixer::starting(scene, 0);
        while let Some(mut block) = mixer.next_block()? {
            if let Some(gain) = gain {
                audio::amplify(&mut block, gain);
            }
            meter.add(&block);
        }
        println!("{hours} h mixed and measured in {:?}", started.elapsed());
        Ok::<_, MediaError>(meter.level())
    };
    println!("the gain is {:?}", audio::gain_for(-14.0, mix).unwrap());
}

#[test]
#[ignore = "exports hours of video; VIDEO_EDITOR_TEST_HOURS sets the length"]
fn a_long_timeline_is_exported() {
    let hours = hours();
    let folder = tempfile::TempDir::new().unwrap();
    let asset = recording(folder.path());
    let timeline = talk_with_music(&asset, hours);
    let small = EditCommand::SetCanvas {
        canvas: timeline.canvas().with_size(320, 180),
    };
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    let request = ExportRequest {
        timeline: Arc::new(apply(&timeline, &[small], &catalog).unwrap()),
        assets: HashMap::from([(asset.id, asset)]),
        output: folder.path().join("out.mp4"),
        loudness: Some(-14.0),
        encoding: Encoding::default(),
        range: None,
    };
    let started = Instant::now();
    GpuExporter::default()
        .export(&request, &CancelFlag::default(), &|_| {})
        .unwrap();
    println!("{hours} h exported in {:?}", started.elapsed());
    let length = Probe.probe(&request.output).unwrap().duration.unwrap();
    assert!((length - ms(hours * 3_600_000)).as_millis().abs() <= 40);
}
