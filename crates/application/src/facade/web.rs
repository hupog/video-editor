use super::{Core, Shared, blocking, fingerprint};
use crate::assistant;
use crate::jobs::Lane;
use crate::mapping::{self, invalid, web as web_mapping};
use async_trait::async_trait;
use contracts::{
    CreditDto, JobId, JobKind, Result, ServiceError, WebItemDto, WebMediaService, WebPageDto,
    WebQueryDto,
};
use domain::{Asset, AssetId, Content, Credit, ProjectId};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

const LONGEST_QUERY: usize = 200;

impl Shared {
    pub(super) fn credit(&self, asset: &Asset) -> Result<Option<Credit>> {
        self.ports
            .settings
            .credit(&asset.content_hash)
            .map_err(mapping::storage("asset"))
    }

    fn keep_credit(&self, path: &PathBuf, credit: &Credit) -> Result<()> {
        if let Err(error) = self.ports.probe.probe(path) {
            if let Err(error) = std::fs::remove_file(path) {
                tracing::warn!(%error, "an unusable download was not removed");
            }
            return Err(mapping::media(error));
        }
        let content_hash = fingerprint(path).map_err(|error| mapping::internal(&error))?;
        self.ports
            .settings
            .save_credit(&content_hash, credit)
            .map_err(mapping::storage("asset"))
    }

    pub(super) fn used_credits(&self, id: ProjectId) -> Result<Vec<CreditDto>> {
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let used: HashSet<AssetId> = timeline
            .unnested()
            .clips()
            .filter_map(|(_, clip)| match clip.content {
                Content::Asset { asset_id, .. } => Some(asset_id),
                _ => None,
            })
            .collect();
        let mut credits = Vec::new();
        for asset in self.assets(id)? {
            if used.contains(&asset.id)
                && let Some(credit) = self.credit(&asset)?
            {
                credits.push(web_mapping::credit(&credit));
            }
        }
        Ok(credits)
    }
}

#[async_trait]
impl WebMediaService for Core {
    async fn search_web(&self, query: WebQueryDto) -> Result<WebPageDto> {
        let mut query = web_mapping::query(query);
        query.text = query.text.trim().chars().take(LONGEST_QUERY).collect();
        if query.text.is_empty() {
            return Err(invalid("the search is empty"));
        }
        let found = self.shared.ports.web.search(&query).await;
        found
            .map(web_mapping::page)
            .map_err(|error| web_mapping::failure(&error))
    }

    async fn web_picture(&self, url: String) -> Result<Vec<u8>> {
        let found = self.shared.ports.web.picture(&url).await;
        found.map_err(|error| web_mapping::failure(&error))
    }

    async fn add_from_web(&self, project: Uuid, item: WebItemDto) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        self.shared.assets(id)?;
        let item = web_mapping::item_from(item);
        let shared = Arc::clone(&self.shared);
        let work = move |job: crate::jobs::JobHandle| async move {
            let folder = shared.ports.web_folder.join(id.to_string());
            let progress = |value| job.progress(value);
            let path = tokio::select! {
                () = assistant::cancelled(&job.cancel) => return Err(ServiceError::Cancelled),
                result = shared.ports.web.download(&item, &folder, &progress) => {
                    result.map_err(|error| web_mapping::failure(&error))?
                }
            };
            blocking(move || {
                shared.keep_credit(&path, &item.credit)?;
                shared.import(id, &[path.to_string_lossy().into_owned()], &job)
            })
            .await
        };
        Ok(self.jobs.spawn(JobKind::Download, Lane::Network, work))
    }

    async fn credits(&self, project: Uuid) -> Result<Vec<CreditDto>> {
        self.shared.used_credits(ProjectId::from_uuid(project))
    }
}
