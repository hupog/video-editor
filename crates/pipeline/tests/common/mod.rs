use domain::{
    Asset, AssetCatalog, AssetId, Canvas, Clip, ClipId, Content, EditCommand, ExportRequest,
    FrameRate, LinkId, MediaProbe, Placement, SequenceId, Speed, TimeCode, Timeline, TrackId,
    TrackKind, apply,
};
use media_io::{Mp4Writer, Nv12, Probe, VideoFormat};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

pub(crate) fn flashing_source(folder: &Path, seconds: usize) -> PathBuf {
    let path = folder.join("source.mp4");
    let format = VideoFormat {
        width: 640,
        height: 360,
        frame_rate: FrameRate::FPS_30,
    };
    let mut writer = Mp4Writer::create(&path, format).unwrap();
    let chroma = vec![128_u8; 640 * 180];
    for frame in 0..seconds * 30 {
        let on = frame % 30 < 3;
        writer
            .write_video(&Nv12 {
                luma: &vec![if on { 235 } else { 16 }; 640 * 360],
                chroma: &chroma,
                stride: 640,
            })
            .unwrap();
        let beep: Vec<[f32; 2]> = (0..1600)
            .map(|index| [if on && index % 48 < 24 { 0.5 } else { 0.0 }; 2])
            .collect();
        writer.write_audio(&beep).unwrap();
    }
    writer.finish().unwrap();
    path
}

pub(crate) fn request(source: &Path, output: PathBuf, cuts: &[(i64, i64)]) -> ExportRequest {
    let asset = Asset {
        id: AssetId::generate(),
        path: source.to_owned(),
        content_hash: "test".into(),
        info: Probe.probe(source).unwrap(),
    };
    let (picture, sound) = (TrackId::generate(), TrackId::generate());
    let add_track = |id, kind| EditCommand::AddTrack {
        id,
        kind,
        name: "track".into(),
        index: usize::MAX,
    };
    let mut commands = vec![
        add_track(picture, TrackKind::Video),
        add_track(sound, TrackKind::Audio),
    ];
    let mut at = TimeCode::ZERO;
    for (from, to) in cuts {
        let link = LinkId::generate();
        let clip = || {
            let mut clip = Clip::new(
                ClipId::generate(),
                at,
                ms(to - from),
                Content::Asset {
                    asset_id: asset.id,
                    source_start: ms(*from),
                    speed: Speed::NORMAL,
                },
            );
            clip.link = Some(link);
            clip
        };
        let mut clips = vec![(picture, clip())];
        if asset.info.has_audio {
            clips.push((sound, clip()));
        }
        commands.push(EditCommand::AddClips {
            clips,
            placement: Placement::Strict,
        });
        at += ms(to - from);
    }
    let base = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    let catalog = AssetCatalog::from([(asset.id, asset.facts())]);
    ExportRequest {
        timeline: Arc::new(apply(&base, &commands, &catalog).unwrap()),
        assets: HashMap::from([(asset.id, asset)]),
        output,
    }
}
