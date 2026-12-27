#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use bootstrap::{Config, Core, start};
use contracts::{
    BrandFileKindDto, BrandKitDto, BrandService, BrandTemplateDto, CaptionLook, CornerDto,
    ExportDto, ExportService, ExportSettingsDto, JobId, JobOutcome, JobService, JobState,
    MediaLibraryService, PlaceMode, ProjectService, TICKS_PER_SECOND, TextStyleDto, ThumbnailDto,
    TimelineCommandDto, TimelineService,
};
use domain::{Encoding, FrameRate, SettingsFacts};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use std::path::Path;
use tempfile::TempDir;
use tokio_stream::StreamExt;
use uuid::Uuid;

const SIZE: usize = 320;

fn core_in(folder: &TempDir) -> Core {
    start(&Config {
        data_dir: folder.path().join("data"),
        speech_model: None,
        ollama_url: String::new(),
        light_copies_limit: u64::MAX,
        facts: SettingsFacts::default(),
    })
    .unwrap()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn video(path: &Path, light: u8) -> String {
    let side = u32::try_from(SIZE).unwrap();
    let format = VideoFormat {
        width: side,
        height: side,
        frame_rate: FrameRate::FPS_30,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(path, format).unwrap();
    for _ in 0..30 {
        let picture = Nv12 {
            luma: &vec![light; SIZE * SIZE],
            chroma: &vec![128; SIZE * SIZE / 2],
            stride: SIZE,
        };
        writer.write_video(&picture).unwrap();
        writer.write_audio(&vec![[0.0; 2]; 1600]).unwrap();
    }
    writer.finish().unwrap();
    text(path)
}

fn checksum(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |mut sum, byte| {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg());
        }
        sum
    })
}

fn red_picture(path: &Path, side: u8) -> String {
    let mut line = vec![0];
    line.extend([220, 20, 20].repeat(usize::from(side)));
    let pixels = line.repeat(usize::from(side));
    let length = u16::try_from(pixels.len()).unwrap();
    let (low, high) = pixels.iter().fold((1_u32, 0_u32), |(low, high), byte| {
        let low = (low + u32::from(*byte)) % 65_521;
        (low, (high + low) % 65_521)
    });
    let mut packed = vec![0x78, 0x01, 0x01];
    packed.extend(length.to_le_bytes());
    packed.extend((!length).to_le_bytes());
    packed.extend(&pixels);
    packed.extend((high << 16 | low).to_be_bytes());
    let header = [0, 0, 0, side, 0, 0, 0, side, 8, 2, 0, 0, 0];
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, body) in [
        (b"IHDR", &header[..]),
        (b"IDAT", &packed[..]),
        (b"IEND", &[][..]),
    ] {
        let named = [&name[..], body].concat();
        file.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
        file.extend(&named);
        file.extend(checksum(&named).to_be_bytes());
    }
    std::fs::write(path, file).unwrap();
    text(path)
}

async fn finished(core: &Core, job: JobId) -> JobOutcome {
    let mut updates = core.watch(job).await.unwrap();
    while let Some(status) = updates.next().await {
        match status.state {
            JobState::Succeeded { outcome } => return outcome,
            JobState::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
    panic!("the job ended without a final state")
}

async fn imported(core: &Core, project: Uuid, path: String) -> Uuid {
    let job = core.import(project, vec![path]).await.unwrap();
    let JobOutcome::AssetsImported { assets } = finished(core, job).await else {
        panic!("the import must add the file");
    };
    assets[0]
}

async fn made_kit(core: &Core, folder: &Path) -> BrandKitDto {
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../render/fonts/Poppins-Bold.ttf");
    let logo = red_picture(&folder.join("rojo.png"), 100);
    let intro = video(&folder.join("entrada.mp4"), 40);
    let add = async |kind, path| core.add_brand_file(kind, path).await.unwrap();
    let font = add(BrandFileKindDto::Font, text(&font)).await;
    BrandKitDto {
        name: "Prueba".into(),
        logos: vec![add(BrandFileKindDto::Logo, logo).await],
        corner: CornerDto::TopLeft,
        logo_size: 0.3,
        intro: Some(add(BrandFileKindDto::Clip, intro).await),
        templates: vec![BrandTemplateDto {
            name: "Titular".into(),
            style: TextStyleDto {
                font: Some(font.clone()),
                ..TextStyleDto::default()
            },
            captions: CaptionLook::Block,
        }],
        fonts: vec![font],
        ..BrandKitDto::default()
    }
}

fn is_red(picture: &ThumbnailDto, across: u32, down: u32) -> bool {
    let column = picture.width * across / 100;
    let row = picture.height * down / 100;
    let place = usize::try_from((row * picture.width + column) * 4).unwrap();
    let pixel = &picture.rgba[place..place + 3];
    pixel[0] > 150 && pixel[1] < 90 && pixel[2] < 90
}

#[tokio::test]
async fn a_kit_from_another_computer_is_seen_in_the_exported_video() {
    let (here, there) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let first = core_in(&here);
    let kit = made_kit(&first, here.path()).await;
    assert_eq!(kit.fonts[0].name, "Poppins Bold");
    first.save_brand_kit(kit.clone()).await.unwrap();
    let package = text(&here.path().join("prueba.vebrand"));
    first.export_brand(package.clone()).await.unwrap();

    let core = core_in(&there);
    assert_eq!(core.import_brand(package).await.unwrap(), kit);
    let project = core.create("Demo".into()).await.unwrap().id;
    let asset = imported(&core, project, video(&there.path().join("gris.mp4"), 120)).await;
    let started = core.snapshot(project).await.unwrap();
    assert_eq!(started.missing_font, None);
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
        track: None,
        at_ticks: started.duration_ticks,
        mode: PlaceMode::Insert,
    };
    let title = TimelineCommandDto::PlaceTitle {
        text: "Hola".into(),
        at_ticks: started.duration_ticks,
        duration_ticks: TICKS_PER_SECOND,
    };
    let edit = vec![place, title];
    core.apply(project, started.revision, edit).await.unwrap();
    let output = text(&there.path().join("final.mp4"));
    let options = ExportDto {
        output: output.clone(),
        formats: Vec::new(),
        social_loudness: false,
        platform: None,
        settings: ExportSettingsDto::default(),
        subtitles: contracts::SubtitleOutputDto::default(),
    };
    let job = core.export(project, options).await.unwrap();
    finished(&core, job).await;

    let result = imported(&core, project, output).await;
    let picture = async |tenth: i64| {
        let at = TICKS_PER_SECOND / 10 * tenth;
        core.thumbnail(project, result, at).await.unwrap()
    };
    let (intro, body) = (picture(4).await, picture(14).await);
    assert!(!is_red(&intro, 15, 14), "the intro has no logo over it");
    assert!(is_red(&body, 15, 14), "the logo is in its corner");
    assert!(!is_red(&body, 85, 14) && !is_red(&body, 2, 14));
}
