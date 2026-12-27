use super::{Core, Shared, blocking};
use crate::mapping;
use async_trait::async_trait;
use contracts::{
    AiCallDto, CleanupDto, GraphicsDto, JobKind, LanguageDto, Result, SpaceDto, SupportService,
    WebFileDto,
};
use domain::{ProjectId, StoredFile};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

mod report;

fn place(path: &Path) -> Option<String> {
    let text = path.to_str()?.replace('\\', "/").to_lowercase();
    let mut parts = text.rsplit('/');
    let (name, project) = (parts.next()?, parts.next()?);
    Some(format!("{project}/{name}"))
}

impl Shared {
    fn light_copies_of(&self, project: Option<ProjectId>) -> Result<HashSet<String>> {
        let Some(project) = project else {
            return Ok(HashSet::new());
        };
        let copy = |asset| {
            self.light_copy(asset)
                .file_name()?
                .to_str()
                .map(str::to_owned)
        };
        Ok(self.assets(project)?.iter().filter_map(copy).collect())
    }

    pub(super) fn mark_light_copies_used(&self, id: ProjectId) -> Result<()> {
        for name in self.light_copies_of(Some(id))? {
            self.ports.files.mark_light_copy_used(&name);
        }
        Ok(())
    }

    fn shrink_light_copies(&self, limit: u64) -> Result<CleanupDto> {
        let shown = self.shown();
        let in_use = self.light_copies_of(shown.project)?;
        let files = self.ports.files.as_ref();
        let (mut freed_bytes, mut kept) = (0, 0);
        let was_alone = files.when_alone(&mut || {
            let mut copies = files.light_copies();
            copies.sort_by_key(|copy| copy.used_at);
            let mut total: u64 = copies.iter().map(|copy| copy.bytes).sum();
            for copy in copies {
                if total <= limit {
                    return;
                }
                if !in_use.contains(&copy.name) && files.remove_light_copy(&copy.name) {
                    freed_bytes += copy.bytes;
                    total -= copy.bytes;
                } else {
                    kept += 1;
                }
            }
        });
        drop(shown);
        Ok(if was_alone {
            CleanupDto::Done { freed_bytes, kept }
        } else {
            CleanupDto::Busy
        })
    }

    pub(super) fn keep_light_copies_in_limit(&self) {
        match self.shrink_light_copies(self.ports.light_copies_limit) {
            Ok(CleanupDto::Done { freed_bytes: 0, .. } | CleanupDto::Busy) => {}
            Ok(CleanupDto::Done { freed_bytes, kept }) => {
                tracing::info!(freed_bytes, kept, "old light copies were removed");
            }
            Err(_) => tracing::warn!("the space of the light copies was not checked"),
        }
    }

    fn unused_web_media(&self) -> Result<Vec<StoredFile>> {
        let projects = self
            .ports
            .projects
            .list()
            .map_err(mapping::storage("project"))?;
        let mut used = HashSet::new();
        for project in projects {
            let assets = self.assets(project.id)?;
            used.extend(assets.iter().filter_map(|asset| place(&asset.path)));
        }
        let mut found = self.ports.files.web_media();
        found.retain(|file| !used.contains(&file.name.to_lowercase()));
        Ok(found)
    }

    fn remove_web_media(&self, ids: &[String]) -> Result<CleanupDto> {
        let files = self.ports.files.as_ref();
        let mut result = Ok((0, 0));
        let was_alone = files.when_alone(&mut || {
            result = self.unused_web_media().map(|unused| {
                let chosen: Vec<_> = unused
                    .iter()
                    .filter(|file| ids.contains(&file.name))
                    .collect();
                let removed: Vec<_> = chosen
                    .iter()
                    .filter(|file| files.remove_web_media(&file.name))
                    .map(|file| file.bytes)
                    .collect();
                (removed.iter().sum(), ids.len() - removed.len())
            });
        });
        let (freed_bytes, kept) = result?;
        Ok(if was_alone {
            CleanupDto::Done { freed_bytes, kept }
        } else {
            CleanupDto::Busy
        })
    }

    fn space(&self) -> SpaceDto {
        let found = self.ports.files.space();
        SpaceDto {
            light_copies: found.light_copies,
            light_copies_limit: self.ports.light_copies_limit,
            web_media: found.web_media,
            speech_models: found.speech_models,
            projects: found.projects,
            logs: found.logs,
        }
    }

    fn calls(&self) -> Result<Vec<AiCallDto>> {
        let calls = self.ports.calls.calls();
        let calls = calls.map_err(mapping::storage("settings"))?;
        Ok(calls.into_iter().map(mapping::support::call).collect())
    }
}

impl Core {
    pub fn tidy(&self) {
        self.shared.keep_light_copies_in_limit();
    }
}

#[async_trait]
impl SupportService for Core {
    async fn space(&self) -> Result<SpaceDto> {
        let shared = Arc::clone(&self.shared);
        blocking(move || Ok(shared.space())).await
    }

    async fn empty_light_copies(&self) -> Result<CleanupDto> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.shrink_light_copies(0)).await
    }

    async fn unused_web_media(&self) -> Result<Vec<WebFileDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || {
            let unused = shared.unused_web_media()?;
            Ok(unused.into_iter().map(mapping::support::web_file).collect())
        })
        .await
    }

    async fn remove_web_media(&self, ids: Vec<String>) -> Result<CleanupDto> {
        if self.jobs.is_working(JobKind::Download) {
            return Ok(CleanupDto::Busy);
        }
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.remove_web_media(&ids)).await
    }

    async fn ai_calls(&self) -> Result<Vec<AiCallDto>> {
        self.shared.calls()
    }

    async fn graphics(&self) -> Result<Option<GraphicsDto>> {
        let machine = Arc::clone(&self.shared.ports.machine);
        blocking(move || Ok(machine.graphics().map(mapping::support::graphics))).await
    }

    async fn diagnostics(&self, language: LanguageDto) -> Result<String> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.report(language)).await
    }

    async fn save_diagnostics(&self, path: String, content: String) -> Result<()> {
        blocking(move || {
            std::fs::write(path, content)
                .map_err(|_| mapping::invalid("the diagnosis could not be written there"))
        })
        .await
    }
}
