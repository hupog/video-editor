use super::{
    FakePlayer, Script, Setup, Writer, brief, clip, core_with, done, finish, import, setup,
};
use contracts::{
    AiConnectionDto, AiEditService, AiModelDto, AiOutcomeDto, AiPurposeDto, CleanupDto, JobState,
    LanguageDto, MediaLibraryService, PlaybackService, ProjectService, SettingsService,
    SupportService,
};
use domain::{Graphics, LogLine, Machine, SettingsFacts};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use uuid::Uuid;

pub(super) struct FakeMachine;

impl Machine for FakeMachine {
    fn version(&self) -> String {
        "1.2.3".into()
    }

    fn system(&self) -> String {
        "test system".into()
    }

    fn media_library(&self) -> String {
        "avcodec 62".into()
    }

    fn graphics(&self) -> Option<Graphics> {
        Some(Graphics {
            name: "Painter".into(),
            driver: String::new(),
            backend: "Vulkan".into(),
            is_software: true,
        })
    }

    fn settings(&self) -> SettingsFacts {
        SettingsFacts {
            has_speech_model: true,
            is_ollama_local: true,
            announces_versions: false,
            custom_shortcuts: 2,
        }
    }

    fn recent_log(&self) -> Vec<LogLine> {
        vec![LogLine {
            at: "2026-01-01T00:00:00Z".into(),
            level: "WARN".into(),
            origin: "pipeline".into(),
            message: "a clip will be silent".into(),
            place: String::new(),
        }]
    }
}

fn copy(folder: &Path, letter: &str, hours_ago: u64) -> PathBuf {
    let copies = folder.join("light-copies");
    std::fs::create_dir_all(&copies).unwrap();
    let path = copies.join(format!("{}.mp4", letter.repeat(64)));
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(40).unwrap();
    let used = SystemTime::now() - Duration::from_hours(hours_ago);
    file.set_modified(used).unwrap();
    path
}

async fn with_light_copy() -> (Setup, application::Core, Uuid) {
    let own = setup(Script::new(false, Vec::new())).await;
    let core = core_with(
        &own.folder,
        Script::new(false, Vec::new()),
        Some(Arc::new(FakePlayer::default())),
        Arc::new(Writer::default()),
    );
    let large = import(&own, &["large.mp4"]).await[0];
    core.open(own.project).unwrap();
    let job = core.prepare_preview(own.project, large).await;
    finish(&core, job.unwrap().unwrap()).await;
    (own, core, large)
}

#[tokio::test]
async fn the_least_used_light_copies_leave_when_the_limit_is_passed() {
    let own = setup(Script::new(false, Vec::new())).await;
    let folder = own.folder.path();
    let oldest = copy(folder, "a", 5);
    let old = copy(folder, "b", 4);
    let recent = copy(folder, "c", 1);
    own.core.tidy();
    assert!(!oldest.exists());
    assert!(old.exists() && recent.exists());
    let space = own.core.space().await.unwrap();
    assert_eq!((space.light_copies, space.light_copies_limit), (80, 100));
}

#[tokio::test]
async fn emptying_keeps_the_copies_of_the_open_video() {
    let (own, core, large) = with_light_copy().await;
    let Setup {
        core: other,
        folder,
        project,
        ..
    } = own;
    let old = copy(folder.path(), "a", 5);
    assert_eq!(core.empty_light_copies().await.unwrap(), CleanupDto::Busy);
    drop(other);
    let emptied = core.empty_light_copies().await.unwrap();
    let done = CleanupDto::Done {
        freed_bytes: 40,
        kept: 1,
    };
    assert_eq!(emptied, done);
    assert!(!old.exists());
    assert_eq!(core.prepare_preview(project, large).await.unwrap(), None);
}

#[tokio::test]
async fn only_web_media_that_no_project_uses_is_offered_and_removed() {
    let own = setup(Script::new(false, Vec::new())).await;
    let place = format!("web-media/{}", own.project);
    std::fs::create_dir_all(own.folder.path().join(&place)).unwrap();
    let used = format!("{place}/Olas-0a1b2c3d.mp4");
    import(&own, &[&used]).await;
    let unused = own.folder.path().join(&place).join("Mar-0a1b2c3e.mp4");
    std::fs::write(&unused, b"12345").unwrap();
    let offered = own.core.unused_web_media().await.unwrap();
    assert_eq!(offered.len(), 1);
    assert_eq!(
        (offered[0].name.as_str(), offered[0].bytes),
        ("Mar-0a1b2c3e.mp4", 5)
    );
    let used_id = format!("{}/Olas-0a1b2c3d.mp4", own.project);
    let ids = vec![used_id, offered[0].id.clone(), "../talk.mp4".into()];
    let removed = own.core.remove_web_media(ids).await.unwrap();
    let expected = CleanupDto::Done {
        freed_bytes: 5,
        kept: 2,
    };
    assert_eq!(removed, expected);
    assert!(!unused.exists());
    assert!(own.folder.path().join(used).is_file());
    assert!(own.folder.path().join("talk.mp4").is_file());
}

#[tokio::test]
async fn every_call_to_the_ai_is_noted_without_its_text() {
    let turns = vec![vec![clip("c1", 0, 3000), done()]];
    let own = setup(Script::new(false, turns)).await;
    let job = own.core.generate_draft(own.project, brief()).await;
    let state = finish(&own.core, job.unwrap()).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let calls = own.core.ai_calls().await.unwrap();
    let call = calls.last().unwrap();
    assert_eq!(call.purpose, AiPurposeDto::Draft);
    assert_eq!(call.connection, AiConnectionDto::Local);
    assert_eq!(call.outcome, AiOutcomeDto::Answered);
    assert_eq!((call.input_tokens, call.output_tokens), (Some(10), Some(5)));
    let noted = serde_json::to_string(&calls).unwrap();
    assert!(!noted.contains("prueba") && !noted.contains("Listo"));
}

#[tokio::test]
async fn a_cancelled_call_is_noted_as_interrupted() {
    let own = setup(Script::new(false, Vec::new())).await;
    let model = AiModelDto {
        connection: AiConnectionDto::ClaudePlan,
        model: "sonnet".into(),
    };
    let waiting = own.core.test_ai(model);
    let stopped = tokio::time::timeout(Duration::from_millis(50), waiting).await;
    assert!(stopped.is_err());
    let calls = own.core.ai_calls().await.unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].purpose, AiPurposeDto::Test);
    assert_eq!(calls[0].outcome, AiOutcomeDto::Interrupted);
    assert_eq!(calls[0].input_tokens, None);
}

#[tokio::test]
async fn the_diagnosis_names_no_project_file_nor_folder() {
    let own = setup(Script::new(false, Vec::new())).await;
    own.core.create("Boda de Ana".into()).await.unwrap();
    let report = own.core.diagnostics(LanguageDto::Spanish).await.unwrap();
    for wanted in [
        "1.2.3",
        "test system",
        "Painter",
        "por procesador",
        "avcodec 62",
        "Atajos cambiados: 2",
        "a clip will be silent",
        "Proyectos: 2",
    ] {
        assert!(report.contains(wanted), "{wanted} is missing in {report}");
    }
    let folder = own.folder.path().to_string_lossy().into_owned();
    for private in ["Boda", "talk", "Demo", folder.as_str()] {
        assert!(!report.contains(private), "{private} is in {report}");
    }
    let target = own.folder.path().join("report.txt");
    let path = target.to_string_lossy().into_owned();
    own.core
        .save_diagnostics(path, report.clone())
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(target).unwrap(), report);
}
