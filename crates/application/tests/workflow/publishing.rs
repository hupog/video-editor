use super::examples::{another_project, draft, export, first_message, ready};
use super::*;
use contracts::{
    AiPurposeDto, ExampleService, LanguageDto, PlatformDto, PostDto, PostService, RatingDto,
    SupportService, WebMediaService,
};
use domain::Encoding;

const TIKTOK: (PlatformDto, LanguageDto) = (PlatformDto::TikTok, LanguageDto::Spanish);

#[derive(Default)]
pub(super) struct Recorder(pub(super) Mutex<Vec<ExportRequest>>);

impl VideoExporter for Recorder {
    fn export(
        &self,
        request: &ExportRequest,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        self.0.lock().unwrap().push(request.clone());
        std::fs::write(&request.output, b"new").unwrap();
        Ok(())
    }
}

fn post(title: &str, description: &str) -> (&'static str, Value) {
    let input = json!({
        "title": title,
        "description": description,
        "hashtags": ["#finanzas", "cierre contable"],
    });
    ("write_post", input)
}

async fn write(setup: &Setup) -> JobState {
    let job = setup
        .core
        .write_post(setup.project, TIKTOK.0, TIKTOK.1)
        .await
        .unwrap();
    finish(&setup.core, job).await
}

#[tokio::test]
async fn a_preset_chooses_every_setting_and_keeps_an_earlier_export() {
    let recorder = Arc::new(Recorder::default());
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let setup = ready(script, recorder.clone()).await;
    draft(&setup, setup.project, ExampleChoiceDto::None).await;
    let earlier = setup.folder.path().join("video.mp4");
    std::fs::write(&earlier, b"earlier").unwrap();
    for (platform, size) in [
        (PlatformDto::YouTube, (1920, 1080)),
        (PlatformDto::LinkedIn, (1080, 1080)),
        (PlatformDto::TikTok, (1080, 1920)),
    ] {
        let wanted = ExportDto {
            platform: Some(platform),
            ..options(earlier.to_string_lossy().into_owned())
        };
        let job = setup.core.export(setup.project, wanted).await.unwrap();
        let state = finish(&setup.core, job).await;
        assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
        let made = recorder.0.lock().unwrap().pop().unwrap();
        let canvas = made.timeline.canvas();
        assert_eq!((canvas.width, canvas.height), size);
        assert_eq!((canvas.frame_rate.num(), canvas.frame_rate.den()), (30, 1));
        assert_eq!(made.loudness, Some(platform.preset().loudness_lufs));
        assert_eq!(made.encoding, Encoding::default());
    }
    assert_eq!(std::fs::read(&earlier).unwrap(), b"earlier");
    for copy in ["video (2).mp4", "video (3).mp4", "video (4).mp4"] {
        assert!(setup.folder.path().join(copy).is_file(), "{copy}");
    }
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!((timeline.width, timeline.height), (1080, 1920));
}

#[tokio::test]
async fn a_preset_never_replaces_a_source_file() {
    let recorder = Arc::new(Recorder::default());
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]]);
    let setup = ready(script, recorder.clone()).await;
    draft(&setup, setup.project, ExampleChoiceDto::None).await;
    let source = setup.folder.path().join("talk.mp4");
    let wanted = ExportDto {
        platform: Some(PlatformDto::TikTok),
        ..options(source.to_string_lossy().into_owned())
    };
    let job = setup.core.export(setup.project, wanted).await.unwrap();
    finish(&setup.core, job).await;
    assert_eq!(std::fs::read(&source).unwrap(), b"media");
}

#[tokio::test]
async fn a_text_to_publish_sends_only_what_the_preview_shows_and_after_consent() {
    let turns = vec![
        vec![clip("c1", 0, 4000), done()],
        vec![post("Cierra antes", "Así lo hace Laura.")],
    ];
    let script = Script::new(true, turns);
    let setup = ready(script.clone(), Arc::new(Recorder::default())).await;
    setup.core.set_cloud_consent(true).await.unwrap();
    draft(&setup, setup.project, ExampleChoiceDto::None).await;
    setup.core.set_cloud_consent(false).await.unwrap();
    let (platform, language) = TIKTOK;
    let refused = setup.core.write_post(setup.project, platform, language);
    assert_eq!(refused.await, Err(ServiceError::ConsentRequired));

    let request = AiRequestDto::Post { platform, language };
    let preview = setup.core.preview_outbound(setup.project, request);
    let preview = preview.await.unwrap();
    for part in [
        "<request>\nUn vídeo de prueba\n</request>",
        "<transcript>\nHola",
        "<text_on_screen>",
        "on TikTok, in Spanish",
        "at most 5 hashtags",
    ] {
        assert!(preview.contains(part), "{part} in {preview}");
    }
    assert!(!preview.contains("talk.mp4") && !preview.contains("Demo"));
    setup.core.set_cloud_consent(true).await.unwrap();
    let written = PostDto {
        title: "Cierra antes".into(),
        description: "Así lo hace Laura.".into(),
        hashtags: vec!["finanzas".into(), "cierrecontable".into()],
        ..PostDto::empty(platform, language)
    };
    assert_eq!(
        write(&setup).await,
        JobState::Succeeded {
            outcome: JobOutcome::PostWritten {
                post: written.clone()
            }
        }
    );
    assert_eq!(first_message(&script, 1), preview);
    assert_eq!(setup.core.posts(setup.project).await.unwrap(), [written]);
    let calls = setup.core.ai_calls().await.unwrap();
    assert!(calls.iter().any(|call| call.purpose == AiPurposeDto::Post));
    let noted = serde_json::to_string(&calls).unwrap();
    assert!(!noted.contains("Laura") && !noted.contains("prueba"));
}

#[tokio::test]
async fn an_edited_text_is_kept_for_its_platform_until_it_is_emptied() {
    let script = Script::new(false, Vec::new());
    let setup = ready(script.clone(), Arc::new(Recorder::default())).await;
    let own = |platform, title: &str| PostDto {
        title: title.into(),
        ..PostDto::empty(platform, LanguageDto::English)
    };
    for post in [
        own(PlatformDto::TikTok, "one"),
        own(PlatformDto::YouTube, "two"),
        own(PlatformDto::TikTok, "three"),
    ] {
        setup.core.save_post(setup.project, post).await.unwrap();
    }
    let Setup {
        core,
        project,
        folder,
    } = setup;
    drop(core);
    let core = core_at(&folder, script);
    let titles =
        |posts: Vec<PostDto>| -> Vec<_> { posts.into_iter().map(|post| post.title).collect() };
    assert_eq!(titles(core.posts(project).await.unwrap()), ["two", "three"]);
    let empty = own(PlatformDto::TikTok, " ");
    core.save_post(project, empty).await.unwrap();
    assert_eq!(titles(core.posts(project).await.unwrap()), ["two"]);
    let huge = own(PlatformDto::TikTok, &"a".repeat(30_000));
    assert!(core.save_post(project, huge).await.is_err());
}

#[tokio::test]
async fn an_answer_that_stays_too_long_fails_and_keeps_the_earlier_text() {
    let long = "a".repeat(3000);
    let turns = vec![
        vec![post("Uno", &long)],
        vec![post("Uno", &long)],
        vec![post("Uno", &long)],
    ];
    let script = Script::new(false, turns);
    let setup = ready(script.clone(), Arc::new(Recorder::default())).await;
    let state = place_and_write(&setup).await;
    assert!(matches!(
        state,
        JobState::Failed {
            error: ServiceError::AssistantFailed { .. }
        }
    ));
    assert_eq!(script.seen.lock().unwrap().len(), 3);
    assert_eq!(setup.core.posts(setup.project).await.unwrap(), []);
}

async fn place_and_write(setup: &Setup) -> JobState {
    let nothing = setup
        .core
        .write_post(setup.project, TIKTOK.0, TIKTOK.1)
        .await;
    assert!(matches!(nothing, Err(ServiceError::Invalid { .. })));
    place(setup, setup.core.assets(setup.project).await.unwrap()[0].id).await;
    write(setup).await
}

async fn place(setup: &Setup, asset: Uuid) {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let command = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: contracts::TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = setup.core.apply(setup.project, revision, vec![command]);
    placed.await.unwrap();
}

#[tokio::test]
async fn owed_credits_leave_room_in_the_text() {
    let setup = ready(
        Script::new(false, Vec::new()),
        Arc::new(Recorder::default()),
    )
    .await;
    place(
        &setup,
        setup.core.assets(setup.project).await.unwrap()[0].id,
    )
    .await;
    let (platform, language) = TIKTOK;
    let preview = || async {
        let request = AiRequestDto::Post { platform, language };
        let shown = setup.core.preview_outbound(setup.project, request);
        shown.await.unwrap()
    };
    let before = preview().await;
    let item = web::found(&setup.core, "olas").await.unwrap();
    let job = setup.core.add_from_web(setup.project, item).await.unwrap();
    finish(&setup.core, job).await;
    let assets = setup.core.assets(setup.project).await.unwrap();
    let added = assets.iter().find(|asset| asset.credit.is_some()).unwrap();
    place(&setup, added.id).await;
    let room = |text: &str| -> usize {
        let after = text.split("never more than ").nth(1).unwrap();
        after.split(',').next().unwrap().parse().unwrap()
    };
    assert!(room(&preview().await) + 100 < room(&before));
}

#[tokio::test]
async fn a_disliked_export_is_not_an_example_until_the_rating_is_removed() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]; 5]);
    let setup = ready(script.clone(), Arc::new(Recorder::default())).await;
    draft(&setup, setup.project, ExampleChoiceDto::None).await;
    let rate = |rating| setup.core.rate_example(setup.project, rating);
    let early = rate(Some(RatingDto::Liked)).await;
    assert!(matches!(early, Err(ServiceError::NotFound { .. })));
    export(&setup, setup.project).await;
    let other = another_project(&setup).await;
    for (round, rating, is_used) in [
        (1, Some(RatingDto::Disliked), false),
        (2, Some(RatingDto::Liked), true),
        (3, None, true),
    ] {
        rate(rating).await.unwrap();
        export(&setup, setup.project).await;
        let known = setup.core.examples().await.unwrap();
        assert_eq!(known[0].rating, rating);
        draft(&setup, other, ExampleChoiceDto::Similar).await;
        let sent = first_message(&script, round);
        assert_eq!(sent.contains("<examples>"), is_used, "{rating:?}");
        assert!(!sent.to_lowercase().contains("liked"));
    }
    rate(Some(RatingDto::Disliked)).await.unwrap();
    let brief = BriefDto {
        example: ExampleChoiceDto::Like(setup.project),
        ..brief()
    };
    let refused = setup.core.generate_draft(other, brief).await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
}

struct Choices(Arc<Script>, Mutex<Vec<String>>);

#[async_trait]
impl AiConnections for Choices {
    fn connect(&self, choice: &ModelChoice) -> Result<Arc<dyn AiProvider>, AiError> {
        self.1.lock().unwrap().push(choice.model.clone());
        Ok(self.0.clone())
    }

    fn lighter(&self, choice: ModelChoice) -> ModelChoice {
        ModelChoice {
            model: format!("light {}", choice.model),
            ..choice
        }
    }

    async fn models(&self, _: Connection) -> Result<Vec<String>, AiError> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn a_text_uses_a_lighter_model_of_the_same_connection_unless_one_is_chosen() {
    let script = Script::new(false, Vec::new());
    let folder = TempDir::new().unwrap();
    let choices = Arc::new(Choices(script.clone(), Mutex::default()));
    let ports = ports(
        &folder,
        script,
        None,
        Arc::new(FakeMedia),
        Arc::new(FakeMedia),
    );
    let core = Core::new(Ports {
        ai: choices.clone(),
        ..ports
    });
    let project = core.create("Demo".into()).await.unwrap().id;
    let ask = || core.write_post(project, TIKTOK.0, TIKTOK.1);
    assert_eq!(ask().await, Err(ServiceError::AssistantOff));
    let model = |model: &str| {
        Some(AiModelDto {
            connection: AiConnectionDto::ClaudePlan,
            model: model.into(),
        })
    };
    for (drafts, changes, posts) in [
        (model("big"), None, None),
        (None, model("other"), None),
        (model("big"), None, model("own")),
    ] {
        let chosen = AiSettingsDto {
            drafts,
            changes,
            posts,
        };
        core.save_ai_settings(chosen).await.unwrap();
        assert!(ask().await.is_err());
    }
    let used = choices.1.lock().unwrap().clone();
    assert_eq!(used, ["light big", "light other", "own"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn texts_saved_at_the_same_time_are_all_kept() {
    let setup = setup(Script::new(false, vec![])).await;
    let core = Arc::new(setup.core);
    for round in 0..30 {
        let saves = PlatformDto::ALL.map(|platform| {
            let core = Arc::clone(&core);
            let post = PostDto {
                title: format!("Texto {round}"),
                ..PostDto::empty(platform, LanguageDto::Spanish)
            };
            tokio::spawn(async move { core.save_post(setup.project, post).await })
        });
        for save in saves {
            save.await.unwrap().unwrap();
        }
        let kept = core.posts(setup.project).await.unwrap();
        let wanted = format!("Texto {round}");
        let found = kept.iter().filter(|post| post.title == wanted).count();
        assert_eq!(found, PlatformDto::ALL.len(), "round {round}");
    }
}
