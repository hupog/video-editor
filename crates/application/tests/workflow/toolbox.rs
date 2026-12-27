use super::{Script, brief, clip, core_at, done, finish, setup};
use contracts::{
    AiEditService, AiSettingsDto, ClipKind, JobState, PickedByDto, ProjectService, ServiceError,
    SettingsService, StartSetDto, TimelineService, ToolDefaultsDto, ToolViewDto, ToolboxService,
    is_in_use, option, options,
};
use domain::{
    AiError, AssistantTurn, Canvas, ChatRequest, Project, ProjectId, ProjectRepository, SequenceId,
    Timeline, ToolCall, Usage,
};
use serde_json::{Value, json};
use std::sync::Arc;
use storage::SqliteRepository;
use tempfile::TempDir;
use uuid::Uuid;

const SLOW: &str = "never answers";

pub(crate) const TOOL: &str = "choose_options";

impl Script {
    pub(crate) async fn choice_of_options(&self) -> Result<AssistantTurn, AiError> {
        let input = self.options.lock().unwrap().clone();
        if input == Some(json!(SLOW)) {
            self.options.lock().unwrap().take();
            std::future::pending::<()>().await;
        }
        let call = |input| ToolCall {
            id: "options".into(),
            name: TOOL.into(),
            input,
        };
        Ok(AssistantTurn {
            calls: vec![call(input.ok_or(AiError::Unavailable)?)],
            native: Value::Null,
            usage: Usage::default(),
        })
    }
}

fn draft(answer: Option<Value>) -> Arc<Script> {
    let script = Script::new(false, vec![vec![clip("c1", 0, 4000)], vec![done()]]);
    *script.options.lock().unwrap() = answer;
    script
}

#[tokio::test]
async fn the_assistant_picks_the_options_of_a_new_project_and_says_why() {
    let answer = json!({"set": "social", "extra": ["color.lut"], "reason": "Es para TikTok."});
    let setup = setup(draft(Some(answer))).await;
    let (core, project) = (&setup.core, setup.project);
    assert_eq!(
        core.tool_view(project).await.unwrap().picked,
        PickedByDto::Start
    );
    let job = core.generate_draft(project, brief()).await.unwrap();
    assert!(matches!(
        finish(core, job).await,
        JobState::Succeeded { .. }
    ));
    let view = core.suggest_tools(project).await.unwrap();
    assert_eq!(core.tool_view(project).await.unwrap(), view);
    assert_eq!(
        (view.start, view.picked),
        (StartSetDto::Social, PickedByDto::Assistant)
    );
    assert!(view.shows("color.lut") && !view.shows("color.wheels"));
    assert_eq!(view.reason, "Es para TikTok.");
}

#[tokio::test]
async fn a_rule_picks_them_when_the_assistant_fails_or_is_off() {
    let setup = setup(draft(None)).await;
    let (core, project) = (&setup.core, setup.project);
    let mut wanted = brief();
    wanted.text = "Un tráiler de cine".into();
    let job = core.generate_draft(project, wanted.clone()).await.unwrap();
    assert!(matches!(
        finish(core, job).await,
        JobState::Succeeded { .. }
    ));
    core.suggest_tools(project).await.unwrap_err();
    let view = core.tool_view(project).await.unwrap();
    assert_eq!(
        (view.start, view.picked),
        (StartSetDto::Cinema, PickedByDto::Rule)
    );

    core.save_ai_settings(AiSettingsDto::default())
        .await
        .unwrap();
    wanted.text = "Un reel".into();
    let off = core.generate_draft(project, wanted).await;
    assert_eq!(off, Err(ServiceError::AssistantOff));
    assert_eq!(
        core.tool_view(project).await.unwrap().start,
        StartSetDto::Social
    );
}

#[tokio::test]
async fn the_choice_of_the_user_is_never_replaced() {
    let answer = json!({"set": "all", "reason": "Todo"});
    let setup = setup(draft(Some(answer))).await;
    let (core, project) = (&setup.core, setup.project);
    let mut mine = core.tool_view(project).await.unwrap();
    mine.pin(option("effect.mask").unwrap(), true);
    core.save_tool_view(project, mine.clone()).await.unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(core, job).await;
    assert_eq!(core.suggest_tools(project).await.unwrap(), mine);
    assert_eq!(core.tool_view(project).await.unwrap(), mine);
}

#[tokio::test]
async fn new_projects_start_from_the_default_and_unknown_options_are_forgotten() {
    let setup = setup(draft(None)).await;
    let core = &setup.core;
    let mut own = ToolViewDto::of(StartSetDto::Social, PickedByDto::User);
    own.pin(option("edit.blade").unwrap(), false);
    let defaults = ToolDefaultsDto {
        own: Some(own.clone()),
        uses_own: true,
        ..ToolDefaultsDto::default()
    };
    core.save_tool_defaults(defaults.clone()).await.unwrap();
    assert_eq!(core.tool_defaults().await.unwrap(), defaults);
    let project = core.create("Otro".into()).await.unwrap().id;
    assert_eq!(core.tool_view(project).await.unwrap(), own);

    let mut odd = own.clone();
    odd.shown.insert("made.up".into());
    core.save_tool_view(project, odd).await.unwrap();
    assert_eq!(core.tool_view(project).await.unwrap(), own);
    let missing = core.save_tool_view(Uuid::now_v7(), own).await;
    assert!(matches!(missing, Err(ServiceError::NotFound { .. })));
}

#[tokio::test]
async fn a_project_made_before_this_choice_keeps_every_option() {
    let folder = TempDir::new().unwrap();
    let core = core_at(&folder, draft(None));
    let storage = SqliteRepository::open(&folder.path().join("db.sqlite")).unwrap();
    let project = Project {
        id: ProjectId::generate(),
        name: "Antiguo".into(),
    };
    let timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    storage.create(&project, &timeline).unwrap();
    let id = *project.id.as_uuid();
    let view = core.tool_view(id).await.unwrap();
    assert_eq!(view.visible().count(), options().count());
    core.generate_draft(id, brief()).await.unwrap_err();
    assert_eq!(core.tool_view(id).await.unwrap(), view);
}

#[tokio::test]
async fn the_assistant_uses_an_option_that_the_user_hides() {
    let pixelate = json!({"refs": ["c1"], "changes": [
        {"property": "pixelate", "value": [70]},
        {"property": "lower_under_speech_db", "value": [6]},
    ]});
    let turns = vec![
        vec![clip("c1", 0, 4000)],
        vec![done()],
        vec![("adjust_clips", pixelate)],
        vec![done()],
    ];
    let script = Script::new(false, turns);
    let setup = setup(Arc::clone(&script)).await;
    let (core, project) = (&setup.core, setup.project);
    let all = ToolViewDto::of(StartSetDto::All, PickedByDto::User);
    core.save_tool_view(project, all).await.unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(core, job).await;
    let mut none = ToolViewDto::of(StartSetDto::Basic, PickedByDto::User);
    for option in options() {
        none.pin(option, false);
    }
    core.save_tool_view(project, none.clone()).await.unwrap();
    assert_eq!(none.visible().count(), 0);
    let job = core.refine(project, "Tapa la imagen".into()).await.unwrap();
    assert!(matches!(
        finish(core, job).await,
        JobState::Succeeded { .. }
    ));
    let timeline = core.snapshot(project).await.unwrap();
    let mut clips = timeline.tracks.iter().flat_map(|track| &track.clips);
    assert!(clips.any(|clip| clip.color.pixelate > 0.6));
    let seen = std::mem::take(&mut *script.seen.lock().unwrap());
    let names = |request: &ChatRequest| -> Vec<_> {
        let names = request.tools.iter().map(|tool| tool.name.clone());
        names.collect()
    };
    assert!(seen.iter().all(|request| names(request) == names(&seen[0])));
    let undone = core.undo(project).await.unwrap();
    let mut clips = undone.tracks.iter().flat_map(|track| &track.clips);
    assert!(!clips.any(|clip| clip.color.pixelate > 0.0));
}

#[tokio::test]
async fn the_assistant_makes_a_mask_follow_the_face() {
    let layer = json!({"action": "add_adjustment_layer", "at_ms": 0, "until_ms": 4000});
    let mask = json!({"ref": "x1", "shape": "ellipse", "follow_face": true});
    let turns = vec![
        vec![clip("c1", 0, 4000)],
        vec![done()],
        vec![("arrange", layer), ("set_mask", mask)],
        vec![done()],
    ];
    let setup = setup(Script::new(false, turns)).await;
    let (core, project) = (&setup.core, setup.project);
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(core, job).await;
    let before = core.snapshot(project).await.unwrap();
    let job = core.refine(project, "Sigue la cara".into()).await.unwrap();
    assert!(matches!(
        finish(core, job).await,
        JobState::Succeeded { .. }
    ));
    let timeline = core.snapshot(project).await.unwrap();
    let layer = timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.kind == ClipKind::Adjustment)
        .unwrap();
    assert!(is_in_use(layer, "effect.mask"));
    let mask = layer.mask.unwrap();
    assert!((mask.x - 0.5).abs() > 0.01 || (mask.y - 0.5).abs() > 0.01);
    assert_eq!(core.undo(project).await.unwrap().tracks, before.tracks);
}

async fn asked(script: &Script) {
    while script.options.lock().unwrap().is_some() {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_draft_ends_when_it_is_saved_even_if_the_options_take_long() {
    let script = draft(Some(json!(SLOW)));
    let setup = setup(Arc::clone(&script)).await;
    let (core, project) = (&setup.core, setup.project);
    let job = core.generate_draft(project, brief()).await.unwrap();
    assert!(matches!(
        finish(core, job).await,
        JobState::Succeeded { .. }
    ));
    let mut mine = ToolViewDto::of(StartSetDto::Basic, PickedByDto::Start);
    mine.pin(option("color.lut").unwrap(), true);
    let choose = async {
        asked(&script).await;
        core.save_tool_view(project, mine.clone()).await.unwrap();
    };
    let (suggested, ()) = tokio::join!(core.suggest_tools(project), choose);
    assert_eq!(suggested, Err(ServiceError::Cancelled));
    assert_eq!(core.tool_view(project).await.unwrap(), mine);
}

#[tokio::test]
async fn asking_for_something_else_stops_choosing_the_options() {
    let script = draft(Some(json!(SLOW)));
    let setup = setup(Arc::clone(&script)).await;
    let (core, project) = (&setup.core, setup.project);
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(core, job).await;
    let ask = async {
        asked(&script).await;
        script.turns.lock().unwrap().push(vec![done()]);
        core.refine(project, "Más corto".into()).await.unwrap()
    };
    let (suggested, job) = tokio::join!(core.suggest_tools(project), ask);
    assert_eq!(suggested, Err(ServiceError::Cancelled));
    assert!(matches!(
        finish(core, job).await,
        JobState::Succeeded { .. }
    ));
    assert_eq!(
        core.tool_view(project).await.unwrap().picked,
        PickedByDto::Rule
    );
}
