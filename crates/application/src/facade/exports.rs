use super::{Core, Shared, blocking, catalog};
use crate::formats::{Delivery, codec};
use crate::jobs::Lane;
use crate::manual;
use crate::mapping::{self, invalid};
use async_trait::async_trait;
use contracts::{
    ExportDto, ExportService, FileFormatDto, JobId, JobKind, JobOutcome, PlatformDto, Result,
};
use domain::{Asset, ExportRequest, ProjectId};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard, PoisonError};
use uuid::Uuid;

const SOCIAL_LOUDNESS: f64 = -14.0;

struct Writing {
    shared: Arc<Shared>,
    requests: Vec<ExportRequest>,
}

impl Drop for Writing {
    fn drop(&mut self) {
        let mut writing = self.shared.writing();
        for request in &self.requests {
            writing.remove(&request.output);
        }
    }
}

fn same_file(source: &Path, output: &Path) -> bool {
    let resolve = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    resolve(source) == resolve(output)
}

impl Shared {
    fn writing(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn export_requests(
        &self,
        id: ProjectId,
        options: &ExportDto,
        writing: &mut HashSet<PathBuf>,
    ) -> Result<Vec<ExportRequest>> {
        let output =
            std::path::absolute(&options.output).map_err(|error| mapping::internal(&error))?;
        let assets = self.assets(id)?;
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        if timeline.clips().next().is_none() {
            return Err(invalid("the timeline is empty"));
        }
        let preset = options.platform.map(PlatformDto::preset);
        let delivery = Delivery {
            settings: options.settings,
            preset,
        };
        let target = preset.map_or(SOCIAL_LOUDNESS, |preset| preset.loudness_lufs);
        let usual = preset.filter(|_| options.formats.is_empty());
        let formats = usual.map_or_else(|| options.formats.clone(), |preset| vec![preset.format]);
        let shapes: Vec<_> = if formats.is_empty() {
            vec![None]
        } else {
            formats.into_iter().map(Some).collect()
        };
        let known = catalog(&assets);
        let mut requests = Vec::with_capacity(shapes.len());
        for shape in &shapes {
            let changed = |timeline: &domain::Timeline, commands: &[_]| {
                domain::apply(timeline, commands, &known).map_err(|error| mapping::edit(&error))
            };
            let mut shaped = Arc::clone(&timeline);
            if let Some(format) = shape {
                let commands = manual::change_format(&shaped, &assets, *format);
                shaped = Arc::new(changed(&shaped, &commands)?);
            }
            let sized = delivery.canvas_change(&shaped, &assets);
            if !sized.is_empty() {
                shaped = Arc::new(changed(&shaped, &sized)?);
            }
            let suffix = shape
                .filter(|_| shapes.len() > 1)
                .map(contracts::FormatDto::file_suffix);
            let output = delivery.output(&output, suffix, writing);
            writing.insert(output.clone());
            requests.push(ExportRequest {
                encoding: delivery.encoding(shaped.canvas())?,
                range: delivery.range(&shaped)?,
                timeline: shaped,
                assets: assets
                    .iter()
                    .map(|asset| (asset.id, asset.clone()))
                    .collect(),
                output,
                loudness: options.social_loudness.then_some(target),
            });
        }
        let is_source =
            |path: &Path| (assets.iter()).any(|asset: &Asset| same_file(&asset.path, path));
        let replaces = |request: &ExportRequest| is_source(&request.output);
        if requests.iter().any(replaces) || (preset.is_none() && is_source(&output)) {
            return Err(invalid("the output would replace a source file"));
        }
        Ok(requests)
    }

    fn reserved(self: &Arc<Self>, id: ProjectId, options: &ExportDto) -> Result<Writing> {
        let mut writing = self.writing();
        let mut taken = writing.clone();
        let requests = self.export_requests(id, options, &mut taken)?;
        *writing = taken;
        Ok(Writing {
            shared: Arc::clone(self),
            requests,
        })
    }

    fn remember_export(&self, id: ProjectId, request: &ExportRequest) {
        if let Err(error) = self.learn(id, &request.timeline) {
            tracing::warn!(%error, "the corrections were not remembered");
        }
        let remembered = self
            .without_brand(id, &request.timeline)
            .and_then(|plain| self.remember_style(id, &plain));
        if let Err(error) = remembered {
            tracing::warn!(%error, "the style was not remembered");
        }
    }
}

#[async_trait]
impl ExportService for Core {
    async fn export(&self, project: Uuid, options: ExportDto) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        let writing = self.shared.reserved(id, &options)?;
        let is_whole_video = options.settings.range_ticks.is_none()
            && options.settings.file.has_picture()
            && options.settings.file.has_sound();
        Ok(self.jobs.spawn(JobKind::Export, Lane::Heavy, move |job| {
            blocking(move || {
                let Writing { shared, requests } = &writing;
                let total = f32::from(u8::try_from(requests.len()).unwrap_or(u8::MAX));
                for (request, done) in requests.iter().zip(0_u8..) {
                    let report = |value| job.progress((f32::from(done) + value) / total);
                    shared
                        .ports
                        .exporter
                        .export(request, &job.cancel, &report)
                        .map_err(mapping::media)?;
                }
                if let Some(request) = requests.first().filter(|_| is_whole_video) {
                    shared.remember_export(id, request);
                }
                let written = |request: &ExportRequest| request.output.display().to_string();
                Ok(JobOutcome::Exported {
                    paths: requests.iter().map(written).collect(),
                })
            })
        }))
    }

    async fn export_formats(&self) -> Result<Vec<FileFormatDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || {
            let working = shared.ports.exporter.codecs();
            let works =
                |file: &FileFormatDto| codec(*file).is_none_or(|codec| working.contains(&codec));
            Ok(FileFormatDto::ALL.into_iter().filter(works).collect())
        })
        .await
    }
}
