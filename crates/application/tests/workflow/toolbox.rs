use super::{Script, brief, clip, core_at, done, finish, setup};
use contracts::{
    AiEditService, AiSettingsDto, JobState, PickedByDto, ProjectService, ServiceError,
    SettingsService, StartSetDto, ToolDefaultsDto, ToolViewDto, ToolboxService, option, options,
};
use domain::{
    AiError, AssistantTurn, Canvas, Project, ProjectId, ProjectRepository, SequenceId, Timeline,
    ToolCall, Usage,
};
use serde_json::{Value, json};
use std::sync::Arc;
use storage::SqliteRepository;
use tempfile::TempDir;
use uuid::Uuid;

pub(crate) const TOOL: &str = "choose_options";

impl Script {
    pub(crate) fn choice_of_options(&self) -> Result<AssistantTurn, AiError> {
        let input = self.options.lock().unwrap().clone();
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
    let view = core.tool_view(project).await.unwrap();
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
