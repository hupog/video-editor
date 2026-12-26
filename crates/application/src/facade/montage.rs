use super::{AiTask, Core, Shared, blocking, rhythm, view};
use crate::drafting::Limit;
use crate::jobs::Lane;
use crate::mapping::{self, invalid};
use crate::{manual, montage};
use async_trait::async_trait;
use contracts::{
    JobId, JobKind, LimitDto, MomentDto, MontageService, ProjectSummary, Result, ServiceError,
    TimelineDto, VersionDto,
};
use domain::{
    ClipId, Content, EditCommand, Origin, Project, ProjectId, Still, TimeCode, Timeline, Version,
    VersionId,
};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const LONGEST_NAME: usize = 80;

fn checked_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(invalid("the version needs a name of at most 80 letters"));
    }
    Ok(name.into())
}

fn version(version: Version) -> VersionDto {
    VersionDto {
        id: *version.id.as_uuid(),
        name: version.name,
        saved_ms: version.saved_ms,
        duration_ticks: version.duration.ticks(),
        clips: version.clips,
    }
}

pub(super) fn limit(limit: LimitDto) -> Limit {
    match limit {
        LimitDto::Clips(clips) => Limit::Clips(clips.into_iter().map(ClipId::from_uuid).collect()),
        LimitDto::Range {
            start_ticks,
            end_ticks,
        } => Limit::Range(
            TimeCode::from_ticks(start_ticks),
            TimeCode::from_ticks(end_ticks),
        ),
    }
}

impl Shared {
    fn split_scenes(&self, id: ProjectId, clip: Uuid) -> Result<Arc<TimelineDto>> {
        let (scope, timeline) = self.around(id, ClipId::from_uuid(clip))?;
        let found = manual::find(&timeline, clip)?.1;
        let Content::Asset { asset_id, .. } = &found.content else {
            return Err(invalid("only media clips have scenes"));
        };
        let analysis = self
            .ports
            .projects
            .analysis(*asset_id)
            .map_err(mapping::storage("asset"))?
            .ok_or_else(|| invalid("analyze this video first"))?;
        let frame = timeline.canvas().frame_rate.frame_duration();
        let commands = montage::scene_cuts(found, &analysis.scene_cuts, frame);
        if commands.is_empty() {
            return Err(invalid("this clip has no change of shot"));
        }
        let revision = self.with_history(id, |history| Ok(history.revision()))?;
        let commands = EditCommand::inside(scope, commands);
        self.edit(id, revision, &commands, Origin::User)
    }

    fn source_moment(&self, id: ProjectId, clip: Uuid, at: TimeCode) -> Result<MomentDto> {
        let (_, timeline) = self.around(id, ClipId::from_uuid(clip))?;
        let clip = manual::find(&timeline, clip)?.1;
        let Content::Asset { asset_id, .. } = &clip.content else {
            return Err(invalid("this clip has no source media"));
        };
        let elapsed = (at - clip.start).max(TimeCode::ZERO).min(clip.duration);
        let frame = timeline.canvas().frame_rate.frame_duration();
        let source = clip.shown_at(elapsed, frame).unwrap_or_default();
        Ok(MomentDto {
            id: *asset_id.as_uuid(),
            at_ticks: source.ticks(),
        })
    }

    fn moments_of(&self, id: ProjectId, asset: Uuid, source: TimeCode) -> Result<Vec<MomentDto>> {
        let scope = self.scope(id);
        let timeline = self.with_history(id, |history| Ok(view(history, scope)))?;
        let rate = timeline.canvas().frame_rate;
        let mut found: Vec<_> = timeline
            .clips()
            .filter(|(_, clip)| {
                matches!(&clip.content, Content::Asset { asset_id, .. } if *asset_id.as_uuid() == asset)
            })
            .filter(|(_, clip)| clip.source_range().is_some_and(|range| range.contains(source)))
            .map(|(_, clip)| MomentDto {
                id: *clip.id.as_uuid(),
                at_ticks: rate
                    .snap(clip.start + clip.elapsed_at(source).unwrap_or_default())
                    .max(clip.start)
                    .ticks(),
            })
            .collect();
        found.sort_by_key(|moment| moment.at_ticks);
        Ok(found)
    }

    fn save_version(&self, id: ProjectId, name: &str) -> Result<VersionDto> {
        let name = checked_name(name)?;
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let saved = Version {
            id: VersionId::generate(),
            name,
            saved_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            duration: timeline.duration(),
            clips: timeline.clips().count(),
        };
        self.ports
            .settings
            .save_version(id, &saved, &timeline)
            .map_err(mapping::storage("version"))?;
        Ok(version(saved))
    }

    fn known_versions(&self, id: ProjectId) -> Result<Vec<Version>> {
        self.ports
            .settings
            .versions(id)
            .map_err(mapping::storage("version"))
    }

    fn saved_versions(&self, id: ProjectId) -> Result<Vec<(Version, Timeline)>> {
        let mut saved = Vec::new();
        for version in self.known_versions(id)? {
            let timeline = self.ports.settings.version(version.id);
            if let Some(timeline) = timeline.map_err(mapping::storage("version"))? {
                let id = VersionId::generate();
                saved.push((Version { id, ..version }, timeline));
            }
        }
        Ok(saved)
    }

    fn known_version(&self, id: ProjectId, version: Uuid) -> Result<VersionId> {
        let version = VersionId::from_uuid(version);
        if self.known_versions(id)?.iter().any(|own| own.id == version) {
            Ok(version)
        } else {
            Err(ServiceError::NotFound {
                entity: "version".into(),
            })
        }
    }

    fn open_version(&self, id: ProjectId, version: Uuid) -> Result<Arc<TimelineDto>> {
        let version = self.known_version(id, version)?;
        let timeline = self
            .ports
            .settings
            .version(version)
            .map_err(mapping::storage("version"))?
            .ok_or_else(|| ServiceError::NotFound {
                entity: "version".into(),
            })?;
        let revision = self.with_history(id, |history| Ok(history.revision()))?;
        let restore = EditCommand::Restore {
            timeline: Box::new(timeline),
        };
        self.edit(id, revision, &[restore], Origin::User)
    }

    fn duplicate(&self, id: ProjectId, name: &str) -> Result<ProjectSummary> {
        let project = Project {
            id: ProjectId::generate(),
            name: checked_name(name)?,
        };
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let failed = mapping::storage("project");
        let settings = &self.ports.settings;
        let script = settings.voice_script(id).map_err(&failed)?;
        let tools = settings.tool_view(id).map_err(&failed)?;
        let stills = settings.stills(id).map_err(&failed)?;
        let versions = self.saved_versions(id)?;
        self.ports
            .projects
            .create(&project, &timeline)
            .map_err(&failed)?;
        for asset in self.assets(id)? {
            self.ports
                .projects
                .add_asset(project.id, &asset)
                .map_err(&failed)?;
        }
        if let Some(script) = script {
            settings
                .save_voice_script(project.id, &script)
                .map_err(&failed)?;
        }
        if let Some(tools) = tools {
            settings
                .save_tool_view(project.id, &tools)
                .map_err(&failed)?;
        }
        if !stills.is_empty() {
            let mut keep = |own: &mut Vec<Still>| {
                own.clone_from(&stills);
                true
            };
            settings
                .change_stills(project.id, &mut keep)
                .map_err(&failed)?;
        }
        for (version, timeline) in versions {
            settings
                .save_version(project.id, &version, &timeline)
                .map_err(&failed)?;
        }
        Ok(super::summary(project))
    }
}

#[async_trait]
impl MontageService for Core {
    async fn split_scenes(&self, project: Uuid, clip: Uuid) -> Result<Arc<TimelineDto>> {
        self.shared
            .split_scenes(ProjectId::from_uuid(project), clip)
    }

    async fn source_moment(&self, project: Uuid, clip: Uuid, at_ticks: i64) -> Result<MomentDto> {
        let at = TimeCode::from_ticks(at_ticks);
        self.shared
            .source_moment(ProjectId::from_uuid(project), clip, at)
    }

    async fn moments_of(
        &self,
        project: Uuid,
        asset: Uuid,
        source_ticks: i64,
    ) -> Result<Vec<MomentDto>> {
        let source = TimeCode::from_ticks(source_ticks);
        self.shared
            .moments_of(ProjectId::from_uuid(project), asset, source)
    }

    async fn refine_within(
        &self,
        project: Uuid,
        request: String,
        wanted: LimitDto,
    ) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        if request.trim().is_empty() {
            return Err(invalid("the request is empty"));
        }
        self.shared.assistant(AiTask::Change)?;
        let limit = limit(wanted);
        self.shared.drafting_within(id, Some(&limit))?;
        let shared = Arc::clone(&self.shared);
        let work = move |job| async move {
            rhythm::measure_music(&shared, id).await?;
            shared.refine(id, &request, Some(&limit), &job).await
        };
        Ok(self.jobs.spawn(JobKind::Refinement, Lane::Network, work))
    }

    async fn versions(&self, project: Uuid) -> Result<Vec<VersionDto>> {
        let known = self.shared.known_versions(ProjectId::from_uuid(project))?;
        Ok(known.into_iter().rev().map(version).collect())
    }

    async fn save_version(&self, project: Uuid, name: String) -> Result<VersionDto> {
        self.shared
            .save_version(ProjectId::from_uuid(project), &name)
    }

    async fn open_version(&self, project: Uuid, version: Uuid) -> Result<Arc<TimelineDto>> {
        self.shared
            .open_version(ProjectId::from_uuid(project), version)
    }

    async fn forget_version(&self, project: Uuid, version: Uuid) -> Result<()> {
        let id = ProjectId::from_uuid(project);
        let version = self.shared.known_version(id, version)?;
        self.shared
            .ports
            .settings
            .forget_version(id, version)
            .map_err(mapping::storage("version"))
    }

    async fn duplicate(&self, project: Uuid, name: String) -> Result<ProjectSummary> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.duplicate(ProjectId::from_uuid(project), &name)).await
    }
}
