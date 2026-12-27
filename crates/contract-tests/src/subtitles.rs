use crate::fake::FakeServices;
use async_trait::async_trait;
use contracts::{ImportedSubtitlesDto, Result, ServiceError, SubtitleService, TimelineService};
use uuid::Uuid;

#[async_trait]
impl SubtitleService for FakeServices {
    async fn import_subtitles(&self, project: Uuid, path: String) -> Result<ImportedSubtitlesDto> {
        if !path.ends_with("srt") && !path.ends_with("vtt") {
            return Err(ServiceError::Invalid {
                reason: "the file has no subtitles that can be read".into(),
            });
        }
        Ok(ImportedSubtitlesDto {
            timeline: self.snapshot(project).await?,
            added: 2,
            ignored: 1,
        })
    }

    async fn export_subtitles(&self, project: Uuid, path: String, _: bool) -> Result<String> {
        self.snapshot(project).await.map(|_| path)
    }
}
