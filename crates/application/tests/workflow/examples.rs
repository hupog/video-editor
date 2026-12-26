use super::*;
use contracts::{ExampleDto, ExampleService};

pub(super) async fn ready(script: Arc<Script>, exporter: Arc<dyn VideoExporter>) -> Setup {
    let Setup {
        project, folder, ..
    } = setup(script.clone()).await;
    let core = core_with(&folder, script, None, exporter);
    Setup {
        core,
        project,
        folder,
    }
}

async fn add(setup: &Setup, name: &str) -> JobState {
    let path = setup.folder.path().join(name);
    std::fs::write(&path, name).unwrap();
    let path = path.to_string_lossy().into_owned();
    let job = setup.core.add_example(path).await.unwrap();
    finish(&setup.core, job).await
}

pub(super) async fn draft(setup: &Setup, project: Uuid, example: ExampleChoiceDto) {
    let brief = BriefDto { example, ..brief() };
    let job = setup.core.generate_draft(project, brief).await.unwrap();
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
}

pub(super) async fn export(setup: &Setup, project: Uuid) {
    let output = setup.folder.path().join("out.mp4");
    let output = options(output.to_string_lossy().into_owned());
    let job = setup.core.export(project, output).await.unwrap();
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
}

pub(super) async fn another_project(setup: &Setup) -> Uuid {
    let project = setup.core.create("Otro".into()).await.unwrap().id;
    let source = setup.folder.path().join("talk.mp4");
    let paths = vec![source.to_string_lossy().into_owned()];
    let job = setup.core.import(project, paths).await.unwrap();
    finish(&setup.core, job).await;
    project
}

pub(super) fn first_message(script: &Script, request: usize) -> String {
    let seen = script.seen.lock().unwrap();
    let starts: Vec<_> = seen
        .iter()
        .filter_map(|request| match &request.messages[..] {
            [ChatMessage::User(text)] => Some(text.clone()),
            _ => None,
        })
        .collect();
    starts[request].clone()
}

async fn stored(setup: &Setup) -> Vec<ExampleDto> {
    setup.core.examples().await.unwrap()
}

#[tokio::test]
async fn an_exported_project_guides_the_next_similar_draft_until_it_is_deleted() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]; 4]);
    let setup = ready(script.clone(), Arc::new(Written)).await;
    draft(&setup, setup.project, ExampleChoiceDto::Similar).await;
    assert!(!first_message(&script, 0).contains("<examples>"));
    export(&setup, setup.project).await;
    export(&setup, setup.project).await;
    let known = stored(&setup).await;
    assert_eq!(known.len(), 1);
    assert_eq!(
        (
            known[0].name.as_str(),
            known[0].brief.as_str(),
            known[0].is_project
        ),
        ("Demo", "Un vídeo de prueba", true)
    );
    assert_eq!((known[0].shots, known[0].titles), (1, Some(0)));

    let other = another_project(&setup).await;
    draft(&setup, other, ExampleChoiceDto::Similar).await;
    let sent = first_message(&script, 1);
    assert!(sent.contains("<examples>") && sent.contains("\"Un vídeo de prueba\""));
    assert!(sent.contains("opens saying: \"Hola\""));
    draft(&setup, other, ExampleChoiceDto::None).await;
    assert!(!first_message(&script, 2).contains("<examples>"));

    setup.core.forget_example(known[0].id).await.unwrap();
    assert_eq!(stored(&setup).await, []);
    draft(&setup, other, ExampleChoiceDto::Similar).await;
    assert!(!first_message(&script, 3).contains("<examples>"));
}

#[tokio::test]
async fn a_finished_video_can_be_added_once_and_chosen_as_a_model() {
    let script = Script::new(true, vec![vec![clip("c1", 0, 4000), done()]]);
    let setup = ready(script.clone(), Arc::new(Written)).await;
    let JobState::Succeeded {
        outcome: JobOutcome::ExampleAdded { id },
    } = add(&setup, "finished.mp4").await
    else {
        panic!("the example must be added");
    };
    add(&setup, "finished.mp4").await;
    let known = stored(&setup).await;
    assert_eq!(known.len(), 1);
    assert_eq!((known[0].id, known[0].shots), (id, 3));
    assert_eq!((known[0].captions, known[0].titles), (None, None));
    assert!(known[0].words_per_minute.is_some());
    assert_eq!(setup.core.assets(setup.project).await.unwrap().len(), 1);

    let brief = BriefDto {
        text: "Nada que ver".into(),
        example: ExampleChoiceDto::Like(id),
        ..brief()
    };
    let request = AiRequestDto::Draft {
        brief: brief.clone(),
    };
    let preview = setup
        .core
        .preview_outbound(setup.project, request)
        .await
        .unwrap();
    assert!(preview.contains("chose this finished video") && preview.contains("3 shots"));
    assert!(!preview.contains("finished.mp4"));
    setup.core.set_cloud_consent(true).await.unwrap();
    let job = setup
        .core
        .generate_draft(setup.project, brief.clone())
        .await
        .unwrap();
    finish(&setup.core, job).await;
    assert_eq!(first_message(&script, 0), preview);

    setup.core.forget_example(id).await.unwrap();
    assert!(matches!(
        setup.core.generate_draft(setup.project, brief).await,
        Err(ServiceError::NotFound { .. })
    ));
}

#[tokio::test]
async fn a_chosen_project_passes_on_its_captions() {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000), done()]; 2]);
    let setup = ready(script, Arc::new(Written)).await;
    draft(&setup, setup.project, ExampleChoiceDto::Similar).await;
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    let change = TimelineCommandDto::SetCaptionLook {
        clip: clips(&timeline, TrackType::Caption)[0].id,
        look: CaptionLook::Karaoke,
    };
    setup
        .core
        .apply(setup.project, timeline.revision, vec![change])
        .await
        .unwrap();
    export(&setup, setup.project).await;
    let other = another_project(&setup).await;
    let model = stored(&setup).await[0].id;
    draft(&setup, other, ExampleChoiceDto::Like(model)).await;
    let timeline = setup.core.snapshot(other).await.unwrap();
    let kind = &clips(&timeline, TrackType::Caption)[0].kind;
    assert!(matches!(
        kind,
        ClipKind::Caption {
            style: CaptionLook::Karaoke,
            ..
        }
    ));
}

#[tokio::test]
async fn an_example_without_a_speech_model_keeps_what_can_be_measured() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let state = add(&setup, "unheard.mp4").await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let known = stored(&setup).await;
    assert_eq!((known[0].shots, known[0].words_per_minute), (3, None));
    let state = add(&setup, "sound.wav").await;
    assert!(matches!(
        state,
        JobState::Failed {
            error: ServiceError::Invalid { .. }
        }
    ));
}

#[test]
fn a_request_without_a_choice_uses_similar_works() {
    let request = json!({"text": "a", "min_seconds": 1, "max_seconds": 2});
    let brief: BriefDto = serde_json::from_value(request).unwrap();
    assert_eq!(brief.example, ExampleChoiceDto::Similar);
}

#[tokio::test]
async fn nesting_clips_does_not_change_the_measured_style() {
    let turns = vec![clip("c1", 0, 2000), clip("c2", 3000, 5000), done()];
    let setup = ready(Script::new(false, vec![turns]), Arc::new(Written)).await;
    draft(&setup, setup.project, ExampleChoiceDto::None).await;
    export(&setup, setup.project).await;
    let loose = stored(&setup).await;
    assert_eq!(loose[0].shots, 2);
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    let every = timeline.tracks.iter().flat_map(|track| &track.clips);
    let nest = TimelineCommandDto::Nest {
        clips: every.map(|clip| clip.id).collect(),
    };
    setup
        .core
        .apply(setup.project, timeline.revision, vec![nest])
        .await
        .unwrap();
    export(&setup, setup.project).await;
    assert_eq!(stored(&setup).await, loose);
}
