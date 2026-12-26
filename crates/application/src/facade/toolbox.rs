use super::{Core, Shared};
use crate::mapping::{self, toolbox as map};
use crate::toolbox;
use async_trait::async_trait;
use contracts::{
    PickedByDto, Result, StartSetDto, ToolDefaultsDto, ToolViewDto, ToolboxService, option,
};
use domain::{AiProvider, CancelFlag, EditorialProfile, ProjectId};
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

    fn pick_tools(&self, id: ProjectId, view: ToolViewDto) -> Result<()> {
        if self.tool_view(id)?.picked == PickedByDto::User {
            return Ok(());
        }
        self.save_tool_view(id, view)
    }

    pub(super) fn suit_tools(&self, id: ProjectId, request: &str) -> Result<()> {
        let view = toolbox::by_rule(request, self.tool_profile()?.as_ref());
        self.pick_tools(id, view)
    }

    pub(super) async fn choose_tools(
        &self,
        id: ProjectId,
        provider: &dyn AiProvider,
        request: &str,
        cancel: &CancelFlag,
    ) {
        if let Err(error) = self.ask_for_tools(id, provider, request, cancel).await {
            tracing::debug!(%error, "the options chosen by rule are kept");
        }
    }

    async fn ask_for_tools(
        &self,
        id: ProjectId,
        provider: &dyn AiProvider,
        request: &str,
        cancel: &CancelFlag,
    ) -> Result<()> {
        if self.tool_view(id)?.picked == PickedByDto::User {
            return Ok(());
        }
        let profile = self.tool_profile()?;
        let view = toolbox::by_assistant(provider, request, profile.as_ref(), cancel).await?;
        self.pick_tools(id, view)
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
        self.shared.save_tool_view(id, view)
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
