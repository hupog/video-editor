use crate::fake::FakeServices;
use async_trait::async_trait;
use contracts::{PickedByDto, Result, StartSetDto, ToolDefaultsDto, ToolViewDto, ToolboxService};
use uuid::Uuid;

pub struct Tools {
    pub view: ToolViewDto,
    pub defaults: ToolDefaultsDto,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            view: ToolViewDto::of(StartSetDto::All, PickedByDto::User),
            defaults: ToolDefaultsDto::default(),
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

    async fn tool_defaults(&self) -> Result<ToolDefaultsDto> {
        Ok(self.studio.tools.lock().unwrap().defaults.clone())
    }

    async fn save_tool_defaults(&self, defaults: ToolDefaultsDto) -> Result<()> {
        self.studio.tools.lock().unwrap().defaults = defaults;
        Ok(())
    }
}
