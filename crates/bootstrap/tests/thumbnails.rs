#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use bootstrap::{Config, start};
use contracts::{JobService, MediaLibraryService, ProjectService, TICKS_PER_SECOND};
use domain::{Encoding, FrameRate, SettingsFacts};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use std::path::Path;
use tempfile::TempDir;
use tokio_stream::StreamExt;

fn write_five_seconds(path: &Path) {
    let format = VideoFormat {
        width: 320,
        height: 180,
        frame_rate: FrameRate::FPS_30,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(path, format).unwrap();
    for level in 16..166_u8 {
        let picture = Nv12 {
            luma: &vec![level; 320 * 180],
            chroma: &vec![128; 320 * 90],
            stride: 320,
        };
        writer.write_video(&picture).unwrap();
    }
    writer.finish().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_video_can_be_deleted_as_soon_as_its_thumbnails_are_ready() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("source.mp4");
    write_five_seconds(&path);
    let core = start(&Config {
        data_dir: folder.path().join("data"),
        speech_model: None,
        ollama_url: "http://localhost:1".into(),
        light_copies_limit: 0,
        facts: SettingsFacts::default(),
    })
    .unwrap();
    let project = core.create("Demo".into()).await.unwrap().id;
    let files = vec![path.to_string_lossy().into_owned()];
    let job = core.import(project, files).await.unwrap();
    let mut updates = core.watch(job).await.unwrap();
    while !updates.next().await.unwrap().state.is_final() {}
    let asset = core.assets(project).await.unwrap()[0].id;
    let light = async |seconds| {
        let at = seconds * TICKS_PER_SECOND;
        core.thumbnail(project, asset, at).await.unwrap().rgba[0]
    };
    let (first, second, third) = tokio::join!(light(0), light(2), light(4));
    assert!(first < second && second < third);
    std::fs::remove_file(path).unwrap();
}
