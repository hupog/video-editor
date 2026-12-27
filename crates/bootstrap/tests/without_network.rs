#![cfg(unix)]
#![cfg_attr(
    unix,
    expect(clippy::unwrap_used, reason = "a failed setup must stop the test")
)]

use bootstrap::{Config, Core, Setup, start};
use contracts::{
    AiConnectionDto, AiEditService, AiModelDto, AiSettingsDto, AnalysisService, BrandColorDto,
    BrandKitDto, BrandService, CreditDto, ExportDto, ExportService, ExportSettingsDto, JobId,
    JobService, JobState, LicenseTermsDto, MediaLibraryService, PlaceMode, ProjectService,
    ServiceError, SettingsService, SetupService, SubtitleOutputDto, TICKS_PER_SECOND,
    TimelineCommandDto, TimelineService, WebItemDto, WebKindDto, WebMediaService, WebQueryDto,
    WebSourceDto,
};
use domain::{Encoding, FrameRate, SettingsFacts};
use media_io::{Mp4Writer, Nv12, VideoFormat};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio_stream::StreamExt;
use uuid::Uuid;

const FOLDER: &str = "VIDEO_EDITOR_TEST_WITHOUT_NETWORK";
const NOWHERE: &str = "http://127.0.0.1:1";
const SOON: Duration = Duration::from_secs(20);
const CLAUDE: &str = r#"#!/bin/sh
cat > /dev/null
echo '{"is_error":true,"result":"API Error: Unable to connect to API (ENOTFOUND)"}'
"#;
const CODEX: &str = r#"#!/bin/sh
cat > /dev/null
echo '{"type":"turn.failed","error":{"message":"stream disconnected before completion: error sending request for url (https://example.test)"}}'
"#;

fn write_video(path: &Path) {
    let format = VideoFormat {
        width: 320,
        height: 180,
        frame_rate: FrameRate::FPS_30,
        encoding: Encoding::default(),
    };
    let mut writer = Mp4Writer::create(path, format).unwrap();
    for level in 60..120_u8 {
        let picture = Nv12 {
            luma: &vec![level; 320 * 180],
            chroma: &vec![128; 320 * 90],
            stride: 320,
        };
        writer.write_video(&picture).unwrap();
    }
    writer.finish().unwrap();
}

fn local_model() -> String {
    let zoom =
        r#"{"name":"set_zoom","arguments":{"ref":"c1","start_percent":150,"end_percent":150}}"#;
    let finish = r#"{"name":"finish_draft","arguments":{"summary":"Hecho"}}"#;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for call in [zoom, finish, finish] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                reader.read_line(&mut head).unwrap();
            }
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map_or(0, |(_, value)| value.trim().parse().unwrap());
            reader.read_exact(&mut vec![0; length]).unwrap();
            let body = format!(
                r#"{{"message":{{"role":"assistant","content":"","tool_calls":[{{"function":{call}}}]}}}}"#
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    address
}

async fn finished(core: &Core, job: JobId) -> JobState {
    let mut updates = core.watch(job).await.unwrap();
    loop {
        let state = updates.next().await.unwrap().state;
        if state.is_final() {
            return state;
        }
    }
}

async fn succeeds(core: &Core, job: JobId) {
    let state = finished(core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
}

async fn choose(core: &Core, connection: AiConnectionDto) {
    let model = AiModelDto {
        connection,
        model: "chosen".into(),
    };
    let chosen = AiSettingsDto {
        drafts: Some(model.clone()),
        changes: Some(model),
        posts: None,
    };
    core.save_ai_settings(chosen).await.unwrap();
}

fn unavailable(service: &str) -> ServiceError {
    ServiceError::Unavailable {
        service: service.into(),
        retry_after_ms: None,
    }
}

async fn edited(core: &Core, folder: &Path) -> Uuid {
    let kit = BrandKitDto {
        name: "Prueba".into(),
        colors: vec![BrandColorDto {
            name: "Rojo".into(),
            value: [200, 0, 0],
        }],
        ..BrandKitDto::default()
    };
    core.save_brand_kit(kit).await.unwrap();
    let source = folder.join("source.mp4");
    write_video(&source);
    let project = core.create("Demo".into()).await.unwrap().id;
    let paths = vec![source.to_string_lossy().into_owned()];
    succeeds(core, core.import(project, paths).await.unwrap()).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    succeeds(core, core.analyze(project, asset).await.unwrap()).await;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let title = TimelineCommandDto::PlaceTitle {
        text: "Hola".into(),
        at_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
    };
    let revision = core.snapshot(project).await.unwrap().revision;
    let commands = vec![place, title];
    core.apply(project, revision, commands).await.unwrap();
    project
}

async fn the_cloud_says_it_is_not_there(core: &Core, project: Uuid) {
    core.set_cloud_consent(true).await.unwrap();
    let before = core.snapshot(project).await.unwrap();
    for connection in [
        AiConnectionDto::ClaudeKey,
        AiConnectionDto::ClaudePlan,
        AiConnectionDto::ChatGptPlan,
    ] {
        choose(core, connection).await;
        let started = Instant::now();
        let job = core.refine(project, "acerca la imagen".into());
        let state = finished(core, job.await.unwrap()).await;
        let expected = JobState::Failed {
            error: unavailable("assistant"),
        };
        assert_eq!(state, expected, "{connection:?}");
        assert!(started.elapsed() < SOON, "{connection:?} is slow");
        assert_eq!(core.snapshot(project).await.unwrap(), before);
    }
}

async fn the_web_fails_softly(core: &Core, project: Uuid) {
    let started = Instant::now();
    for source in [WebSourceDto::Commons, WebSourceDto::Openverse] {
        let query = WebQueryDto {
            text: "olas".into(),
            kind: WebKindDto::Image,
            source,
            page: 1,
        };
        assert_eq!(core.search_web(query).await, Err(unavailable("web")));
    }
    let item = WebItemDto {
        credit: CreditDto {
            title: "Olas".into(),
            author: "Ana".into(),
            license: "CC0".into(),
            license_url: String::new(),
            origin_url: "https://example.org/olas".into(),
            terms: LicenseTermsDto::Free,
        },
        kind: WebKindDto::Image,
        file_url: "https://example.org/olas.png".into(),
        preview_url: None,
        width: 10,
        height: 10,
        duration_ticks: None,
        bytes: None,
    };
    let job = core.add_from_web(project, item).await.unwrap();
    let expected = JobState::Failed {
        error: unavailable("web"),
    };
    assert_eq!(finished(core, job).await, expected);
    let setup = Setup::load().unwrap();
    assert_eq!(setup.newer_version().await, None);
    assert!(started.elapsed() < SOON);
    assert_eq!(core.assets(project).await.unwrap().len(), 1);
}

#[test]
fn everything_but_the_cloud_works_without_network() {
    let folder = TempDir::new().unwrap();
    for (name, content) in [("claude", CLAUDE), ("codex", CODEX)] {
        let path = folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let usual = std::env::var("PATH").unwrap();
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "a_day_without_network", "--ignored"])
        .env("PATH", format!("{}:{usual}", folder.path().display()))
        .env("ANTHROPIC_API_KEY", "fake")
        .env_remove("ANTHROPIC_BASE_URL")
        .env("HOME", folder.path())
        .env("VIDEO_EDITOR_CONFIG_DIR", folder.path().join("settings"))
        .env(FOLDER, folder.path());
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        command.env(name, NOWHERE).env(name.to_lowercase(), NOWHERE);
    }
    for name in ["NO_PROXY", "no_proxy"] {
        command.env_remove(name);
    }
    assert!(command.status().unwrap().success());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "another test starts it with every address out of reach"]
async fn a_day_without_network() {
    let Some(folder) = std::env::var_os(FOLDER) else {
        return;
    };
    let folder = Path::new(&folder);
    let core = start(&Config {
        data_dir: folder.join("data"),
        speech_model: None,
        ollama_url: local_model(),
        light_copies_limit: 0,
        facts: SettingsFacts::default(),
    })
    .unwrap();
    let project = edited(&core, folder).await;
    the_cloud_says_it_is_not_there(&core, project).await;
    the_web_fails_softly(&core, project).await;

    core.set_cloud_consent(false).await.unwrap();
    choose(&core, AiConnectionDto::Local).await;
    let before = core.snapshot(project).await.unwrap().revision;
    let job = core.refine(project, "acerca la imagen".into());
    succeeds(&core, job.await.unwrap()).await;
    let after = core.snapshot(project).await.unwrap();
    assert_eq!(after.revision, before + 1);

    let output = folder.join("out.mp4");
    let wanted = ExportDto {
        output: output.to_string_lossy().into_owned(),
        formats: Vec::new(),
        social_loudness: true,
        platform: None,
        settings: ExportSettingsDto::default(),
        subtitles: SubtitleOutputDto::InVideo,
    };
    succeeds(&core, core.export(project, wanted).await.unwrap()).await;
    assert!(output.metadata().unwrap().len() > 0);
}
