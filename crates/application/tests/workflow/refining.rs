use super::*;
use contracts::{ColorDto, EffectChangeDto, EffectKindDto, LimitDto, MontageService};

const SECOND: i64 = contracts::TICKS_PER_SECOND;

struct Breaking {
    first: Mutex<Option<(&'static str, Value)>>,
    error: fn() -> AiError,
}

#[async_trait]
impl AiProvider for Breaking {
    fn model(&self) -> &'static str {
        "breaking"
    }

    fn is_remote(&self) -> bool {
        false
    }

    async fn converse(&self, _: &ChatRequest) -> Result<AssistantTurn, AiError> {
        let (name, input) = self.first.lock().unwrap().take().ok_or_else(self.error)?;
        Ok(AssistantTurn {
            calls: vec![ToolCall {
                id: "0".into(),
                name: name.into(),
                input,
            }],
            native: Value::Null,
            usage: Usage::default(),
        })
    }
}

struct Broken(fn() -> AiError);

#[async_trait]
impl AiConnections for Broken {
    fn connect(&self, _: &ModelChoice) -> Result<Arc<dyn AiProvider>, AiError> {
        Ok(Arc::new(Breaking {
            first: Mutex::new(Some(zoom("c2", 150))),
            error: self.0,
        }))
    }

    async fn models(&self, _: Connection) -> Result<Vec<String>, AiError> {
        Ok(Vec::new())
    }
}

fn zoom(name: &str, percent: u16) -> (&'static str, Value) {
    (
        "set_zoom",
        json!({"ref": name, "start_percent": percent, "end_percent": percent}),
    )
}

fn pictures(timeline: &TimelineDto) -> Vec<Uuid> {
    let shown = clips(timeline, TrackType::Video).into_iter();
    shown.map(|clip| clip.id).collect()
}

async fn made_by_hand(setup: &Setup) -> Arc<TimelineDto> {
    let (core, project) = (&setup.core, setup.project);
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = |from: i64, at: i64| TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: from * SECOND,
        duration_ticks: 4 * SECOND,
        track: None,
        at_ticks: at * SECOND,
        mode: PlaceMode::Overwrite,
    };
    let marker = TimelineCommandDto::AddMarker {
        at_ticks: SECOND,
        label: "Mira".into(),
    };
    let commands = vec![place(0, 0), place(10, 4), place(20, 8), marker];
    let placed = core.apply(project, 0, commands).await.unwrap();
    let [first, _, last] = pictures(&placed)[..] else {
        panic!("three clips were placed");
    };
    let color = ColorDto {
        exposure: 0.5,
        ..ColorDto::default()
    };
    let change = EffectChangeDto::Add {
        kind: EffectKindDto::Glow,
    };
    let commands = vec![
        TimelineCommandDto::SetColor { clip: first, color },
        TimelineCommandDto::ChangeEffects { clip: last, change },
    ];
    core.apply(project, 1, commands).await.unwrap()
}

fn limits(before: &TimelineDto) -> [Option<LimitDto>; 3] {
    let range = LimitDto::Range {
        start_ticks: 4 * SECOND,
        end_ticks: 8 * SECOND,
    };
    let chosen = LimitDto::Clips(vec![pictures(before)[1]]);
    [None, Some(chosen), Some(range)]
}

async fn ask(setup: &Setup, limit: Option<LimitDto>) -> JobId {
    let (core, project) = (&setup.core, setup.project);
    let request = "acerca el segundo".to_owned();
    let started = match limit {
        Some(limit) => core.refine_within(project, request, limit).await,
        None => core.refine(project, request).await,
    };
    started.unwrap()
}

async fn now(setup: &Setup) -> Arc<TimelineDto> {
    setup.core.snapshot(setup.project).await.unwrap()
}

#[tokio::test]
async fn only_what_was_asked_changes_even_with_wrong_and_extra_calls_and_one_undo_reverts_it() {
    let wrong = vec![
        ("explode", json!({})),
        zoom("c9", 150),
        zoom("c2", 9000),
        (
            "adjust_clips",
            json!({"refs": ["c2", "c9"], "changes": [{"property": "exposure", "value": [1.0]}]}),
        ),
        ("remove_clip", json!({"ref": 3})),
        done(),
    ];
    let extra = vec![
        zoom("c2", 150),
        done(),
        done(),
        ("remove_clip", json!({"ref": "c1"})),
        ("add_title", json!({"clip_ref": "c2", "text": "Sobra"})),
    ];
    for part in 0..3 {
        let turns = vec![wrong.clone(), extra.clone()];
        let setup = setup(Script::new(false, turns)).await;
        let before = made_by_hand(&setup).await;
        let job = ask(&setup, limits(&before)[part].clone()).await;
        let state = finish(&setup.core, job).await;
        assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");

        let after = now(&setup).await;
        let mut expected = before.tracks.clone();
        let changed = expected.iter_mut().flat_map(|track| &mut track.clips);
        let chosen = pictures(&before)[1];
        for clip in changed.filter(|clip| clip.id == chosen) {
            clip.look.scale = 1.5;
        }
        assert_eq!(after.tracks, expected, "part {part}");
        assert_eq!(after.markers, before.markers);
        assert_eq!(after.revision, before.revision + 1);
        let undone = setup.core.undo(setup.project).await.unwrap();
        assert_eq!(undone.tracks, before.tracks);
        let redone = setup.core.redo(setup.project).await.unwrap();
        assert_eq!(redone.tracks, after.tracks);
    }
}

#[tokio::test]
async fn a_change_that_fails_halfway_or_is_cancelled_leaves_the_edit_as_it_was() {
    let setup = setup(Script::new(false, vec![vec![zoom("c2", 150)]])).await;
    let before = made_by_hand(&setup).await;
    let errors: [fn() -> AiError; 6] = [
        || AiError::Unavailable,
        || AiError::Timeout,
        || AiError::Refused,
        || AiError::RateLimited {
            retry_after_ms: Some(1),
        },
        || AiError::Incomplete("length".into()),
        || AiError::Protocol("not json".into()),
    ];
    for error in errors {
        for limit in limits(&before) {
            let known = Script::new(false, Vec::new());
            let fakes = (Arc::new(FakeMedia), Arc::new(FakeMedia));
            let ports = Ports {
                ai: Arc::new(Broken(error)),
                ..ports(&setup.folder, known, None, fakes.0, fakes.1)
            };
            let core = Core::new(ports);
            let request = "acerca el segundo".to_owned();
            let job = match limit {
                Some(limit) => core.refine_within(setup.project, request, limit).await,
                None => core.refine(setup.project, request).await,
            };
            let state = finish(&core, job.unwrap()).await;
            assert!(matches!(state, JobState::Failed { .. }), "{state:?}");
            assert_eq!(core.snapshot(setup.project).await.unwrap(), before);
        }
    }
    let job = ask(&setup, None).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    setup.core.cancel(job).await.unwrap();
    assert_eq!(finish(&setup.core, job).await, JobState::Cancelled);
    assert_eq!(now(&setup).await, before);
}

#[tokio::test]
async fn a_reply_that_changes_nothing_adds_no_step() {
    for part in 0..3 {
        let setup = setup(Script::new(false, vec![vec![done()]])).await;
        let before = made_by_hand(&setup).await;
        let job = ask(&setup, limits(&before)[part].clone()).await;
        let state = finish(&setup.core, job).await;
        assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
        assert_eq!(now(&setup).await, before, "part {part}");
    }
}

#[tokio::test]
async fn a_face_is_followed_only_between_the_marks() {
    let follow = json!({"action": "follow_face", "refs": ["c3"]});
    let turns = vec![vec![("arrange", follow), done()]];
    let setup = setup(Script::new(false, turns)).await;
    let before = made_by_hand(&setup).await;
    let range = LimitDto::Range {
        start_ticks: 5 * SECOND,
        end_ticks: 7 * SECOND,
    };
    let job = ask(&setup, Some(range)).await;
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let after = now(&setup).await;
    let moved: Vec<_> = clips(&after, TrackType::Video)
        .into_iter()
        .filter(|clip| !clip.keyframes.is_empty() || clip.look != LookDto::default())
        .map(|clip| (clip.start_ticks / SECOND, clip.duration_ticks / SECOND))
        .collect();
    assert_eq!(moved, [(5, 2)]);
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, before.tracks);
}
