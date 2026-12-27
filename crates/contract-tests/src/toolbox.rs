use crate::fake::FakeServices;
use async_trait::async_trait;
use contracts::{PickedByDto, Result, StartSetDto, ToolDefaultsDto, ToolViewDto, ToolboxService};
use uuid::Uuid;

pub struct Tools {
    pub view: ToolViewDto,
    pub defaults: ToolDefaultsDto,
    pub suggested: Option<ToolViewDto>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            view: ToolViewDto::of(StartSetDto::All, PickedByDto::User),
            defaults: ToolDefaultsDto::default(),
            suggested: None,
        }
    }
}

#[async_trait]
impl ToolboxService for FakeServices {
    async fn tool_view(&self, _: Uuid) -> Result<ToolViewDto> {
        Ok(self.studio.tools.lock().unwrap().view.clone())
    }

    async fn save_tool_view(&self, _: Uuid, view: ToolViewDto) -> Result<()> {
        self.studio.tools.lock().unwrap().view = view;
        Ok(())
    }

    async fn suggest_tools(&self, _: Uuid) -> Result<ToolViewDto> {
        let mut tools = self.studio.tools.lock().unwrap();
        if let Some(suggested) = tools.suggested.take() {
            tools.view = suggested;
        }
        Ok(tools.view.clone())
    }

    async fn tool_defaults(&self) -> Result<ToolDefaultsDto> {
        Ok(self.studio.tools.lock().unwrap().defaults.clone())
    }

    async fn save_tool_defaults(&self, defaults: ToolDefaultsDto) -> Result<()> {
        self.studio.tools.lock().unwrap().defaults = defaults;
        Ok(())
    }
}
