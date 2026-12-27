use super::{AiTask, Core, Shared};
use crate::mapping::{self, toolbox as map};
use crate::toolbox;
use async_trait::async_trait;
use contracts::{
    PickedByDto, Result, ServiceError, StartSetDto, ToolDefaultsDto, ToolViewDto, ToolboxService,
    option,
};
use domain::{CancelFlag, EditorialProfile, ProjectId};
use std::sync::{MutexGuard, PoisonError};
use uuid::Uuid;

impl Shared {
    fn tool_view(&self, id: ProjectId) -> Result<ToolViewDto> {
        let stored = self
            .ports
            .settings
            .tool_view(id)
            .map_err(mapping::storage("settings"))?;
        Ok(stored.map_or_else(
            || ToolViewDto::of(StartSetDto::All, PickedByDto::User),
            map::view,
        ))
    }

    fn save_tool_view(&self, id: ProjectId, mut view: ToolViewDto) -> Result<()> {
        view.shown.retain(|id| option(id).is_some());
        view.hidden.retain(|id| option(id).is_some());
        self.ports
            .settings
            .save_tool_view(id, &map::view_from(view))
            .map_err(mapping::storage("settings"))
    }

    fn tool_defaults(&self) -> Result<ToolDefaultsDto> {
        let stored = self
            .ports
            .settings
            .tool_defaults()
            .map_err(mapping::storage("settings"))?;
        Ok(map::defaults(stored.unwrap_or_default()))
    }

    fn tool_profile(&self) -> Result<Option<EditorialProfile>> {
        self.ports
            .settings
            .profile()
            .map_err(mapping::storage("profile"))
    }

    pub(super) fn start_tools(&self, id: ProjectId) -> Result<()> {
        self.save_tool_view(id, self.tool_defaults()?.view())
    }

    fn choosing(&self) -> MutexGuard<'_, CancelFlag> {
        self.choosing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn stop_choosing(&self) {
        self.choosing().cancel();
    }

    pub(super) fn suit_tools(&self, id: ProjectId, request: &str) -> Result<()> {
        self.stop_choosing();
        if self.tool_view(id)?.picked == PickedByDto::User {
            return Ok(());
        }
        let view = toolbox::by_rule(request, self.tool_profile()?.as_ref());
        self.save_tool_view(id, view)
    }

    async fn suggest_tools(&self, id: ProjectId) -> Result<ToolViewDto> {
        let current = self.tool_view(id)?;
        let brief = self
            .ports
            .projects
            .last_brief(id)
            .map_err(mapping::storage("project"))?;
        let Some(brief) = brief.filter(|_| current.picked != PickedByDto::User) else {
            return Ok(current);
        };
        let provider = self.assistant(AiTask::Draft)?;
        let profile = self.tool_profile()?;
        let cancel = CancelFlag::default();
        self.choosing().clone_from(&cancel);
        let view = toolbox::by_assistant(provider.as_ref(), &brief.text, profile.as_ref(), &cancel)
            .await?;
        let choosing = self.choosing();
        if cancel.is_cancelled() {
            return Err(ServiceError::Cancelled);
        }
        self.save_tool_view(id, view)?;
        drop(choosing);
        self.tool_view(id)
    }
}

#[async_trait]
impl ToolboxService for Core {
    async fn tool_view(&self, project: Uuid) -> Result<ToolViewDto> {
        let id = ProjectId::from_uuid(project);
        self.shared.with_history(id, |_| Ok(()))?;
        self.shared.tool_view(id)
    }

    async fn save_tool_view(&self, project: Uuid, view: ToolViewDto) -> Result<()> {
        let id = ProjectId::from_uuid(project);
        self.shared.with_history(id, |_| Ok(()))?;
        let choosing = self.shared.choosing();
        choosing.cancel();
        let saved = self.shared.save_tool_view(id, view);
        drop(choosing);
        saved
    }

    async fn suggest_tools(&self, project: Uuid) -> Result<ToolViewDto> {
        let id = ProjectId::from_uuid(project);
        self.shared.with_history(id, |_| Ok(()))?;
        self.shared.suggest_tools(id).await
    }

    async fn tool_defaults(&self) -> Result<ToolDefaultsDto> {
        self.shared.tool_defaults()
    }

    async fn save_tool_defaults(&self, defaults: ToolDefaultsDto) -> Result<()> {
        self.shared
            .ports
            .settings
            .save_tool_defaults(&map::defaults_from(defaults))
            .map_err(mapping::storage("settings"))
    }
}
