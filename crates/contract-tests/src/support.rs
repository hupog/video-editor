use crate::fake::FakeServices;
use async_trait::async_trait;
use contracts::{
    AiCallDto, AiConnectionDto, AiOutcomeDto, AiPurposeDto, CleanupDto, GraphicsDto, LanguageDto,
    Result, SpaceDto, SupportService, WebFileDto,
};
use std::sync::Mutex;

pub struct Storeroom {
    pub space: Mutex<SpaceDto>,
    pub unused: Mutex<Vec<WebFileDto>>,
    pub saved: Mutex<Vec<(String, String)>>,
}

impl Default for Storeroom {
    fn default() -> Self {
        Self {
            space: Mutex::new(SpaceDto {
                light_copies: 3_000_000_000,
                light_copies_limit: 20_000_000_000,
                web_media: 5_000_000,
                ..SpaceDto::default()
            }),
            unused: Mutex::new(vec![WebFileDto {
                id: "project/Mar-0a1b2c3d.webm".into(),
                name: "Mar-0a1b2c3d.webm".into(),
                bytes: 5_000_000,
            }]),
            saved: Mutex::default(),
        }
    }
}

#[async_trait]
impl SupportService for FakeServices {
    async fn space(&self) -> Result<SpaceDto> {
        Ok(*self.storeroom.space.lock().unwrap())
    }

    async fn empty_light_copies(&self) -> Result<CleanupDto> {
        let mut space = self.storeroom.space.lock().unwrap();
        let freed_bytes = std::mem::take(&mut space.light_copies);
        Ok(CleanupDto::Done {
            freed_bytes,
            kept: 0,
        })
    }

    async fn unused_web_media(&self) -> Result<Vec<WebFileDto>> {
        Ok(self.storeroom.unused.lock().unwrap().clone())
    }

    async fn remove_web_media(&self, ids: Vec<String>) -> Result<CleanupDto> {
        let mut unused = self.storeroom.unused.lock().unwrap();
        let (removed, left): (Vec<_>, Vec<_>) = std::mem::take(&mut *unused)
            .into_iter()
            .partition(|file| ids.contains(&file.id));
        *unused = left;
        Ok(CleanupDto::Done {
            freed_bytes: removed.iter().map(|file| file.bytes).sum(),
            kept: ids.len() - removed.len(),
        })
    }

    async fn ai_calls(&self) -> Result<Vec<AiCallDto>> {
        Ok(vec![AiCallDto {
            at_ms: 0,
            purpose: AiPurposeDto::Draft,
            connection: AiConnectionDto::Local,
            model: "gemma".into(),
            input_tokens: Some(10),
            output_tokens: Some(5),
            duration_ms: 1500,
            outcome: AiOutcomeDto::Answered,
        }])
    }

    async fn graphics(&self) -> Result<Option<GraphicsDto>> {
        Ok(Some(GraphicsDto {
            name: "Demo".into(),
            is_software: false,
        }))
    }

    async fn diagnostics(&self, _: LanguageDto) -> Result<String> {
        Ok("== Demo ==".into())
    }

    async fn save_diagnostics(&self, path: String, content: String) -> Result<()> {
        self.storeroom.saved.lock().unwrap().push((path, content));
        Ok(())
    }
}
