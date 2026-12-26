use super::{AiTask, Core, Shared};
use crate::jobs::{JobHandle, Lane};
use crate::mapping::{self, invalid, posts as post_mapping};
use crate::post::{self, Limits, Material};
use async_trait::async_trait;
use contracts::{
    JobId, JobKind, JobOutcome, LanguageDto, PlatformDto, PostDto, PostService, Result, letters,
};
use domain::{Analyses, ProjectId};
use std::sync::Arc;
use uuid::Uuid;

const LONGEST_SAVED_TEXT: usize = 20_000;

impl Shared {
    fn stored_posts(&self, id: ProjectId) -> Result<Vec<PostDto>> {
        let posts = self
            .ports
            .settings
            .posts(id)
            .map_err(mapping::storage("settings"))?;
        Ok(posts.into_iter().map(post_mapping::post).collect())
    }

    fn keep_post(&self, id: ProjectId, post: PostDto) -> Result<()> {
        self.with_history(id, |_| {
            let mut posts = self.stored_posts(id)?;
            posts.retain(|known| known.platform != post.platform);
            if !post.is_empty() {
                posts.push(post);
            }
            let posts: Vec<_> = posts.into_iter().map(post_mapping::post_from).collect();
            self.ports
                .settings
                .save_posts(id, &posts)
                .map_err(mapping::storage("settings"))
        })
    }

    pub(super) fn post_message(
        &self,
        id: ProjectId,
        platform: PlatformDto,
        language: LanguageDto,
    ) -> Result<(String, Limits)> {
        let timeline = self.with_history(id, |history| Ok(history.timeline().unnested()))?;
        let mut analyses = Analyses::new();
        for asset in self.assets(id)? {
            let found = self.ports.projects.analysis(asset.id);
            let found = found.map_err(mapping::storage("asset"))?;
            analyses.extend(found.map(|found| (asset.id, found)));
        }
        let material = Material {
            spoken: domain::spoken(&timeline, &analyses),
            on_screen: post::on_screen(&timeline),
        };
        let brief = self.ports.projects.last_brief(id);
        let brief = brief.map_err(mapping::storage("project"))?;
        if material.is_empty() && brief.is_none() {
            return Err(invalid("there is nothing to write about yet"));
        }
        let owed = PostDto::empty(platform, language)
            .owed(&self.used_credits(id)?)
            .map_or(0, |owed| letters(&owed));
        let limits = Limits::of(platform, owed);
        let profile = self.ports.settings.profile();
        let profile = profile.map_err(mapping::storage("profile"))?;
        let message = post::message(
            (platform, language),
            &limits,
            brief.as_ref(),
            profile.as_ref(),
            &material,
        );
        Ok((message, limits))
    }

    async fn write_post(
        &self,
        id: ProjectId,
        target: (PlatformDto, LanguageDto),
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let provider = self.assistant(AiTask::Post)?;
        let (message, limits) = self.post_message(id, target.0, target.1)?;
        let progress = |value| job.progress(value);
        let post = post::write(
            provider.as_ref(),
            target,
            &limits,
            message,
            &job.cancel,
            progress,
        )
        .await?;
        self.keep_post(id, post.clone())?;
        Ok(JobOutcome::PostWritten { post })
    }
}

#[async_trait]
impl PostService for Core {
    async fn write_post(
        &self,
        project: Uuid,
        platform: PlatformDto,
        language: LanguageDto,
    ) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        self.shared.assistant(AiTask::Post)?;
        self.shared.post_message(id, platform, language)?;
        let shared = Arc::clone(&self.shared);
        Ok(self
            .jobs
            .spawn(JobKind::Post, Lane::Network, move |job| async move {
                shared.write_post(id, (platform, language), &job).await
            }))
    }

    async fn posts(&self, project: Uuid) -> Result<Vec<PostDto>> {
        self.shared.stored_posts(ProjectId::from_uuid(project))
    }

    async fn save_post(&self, project: Uuid, post: PostDto) -> Result<()> {
        if letters(&post.text(&[])) + letters(&post.title) > LONGEST_SAVED_TEXT {
            return Err(invalid("the text to publish is too long"));
        }
        self.shared.keep_post(ProjectId::from_uuid(project), post)
    }
}
