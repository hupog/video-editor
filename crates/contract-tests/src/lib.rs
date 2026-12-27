#![expect(
    clippy::unwrap_used,
    reason = "this crate only runs inside tests, where a broken rule must stop the test"
)]

mod exchange;
mod fake;
mod rhythm;
mod studio;
mod toolbox;

pub use fake::FakeServices;
pub use studio::Studio;
pub use toolbox::Tools;
mod subtitles;
mod support;
pub use support::Storeroom;

use contracts::{
    AiConnectionDto, AiModelDto, AiSettingsDto, CONTRACT_VERSION, EditorialProfileDto, EventStream,
    IntegrationEvent, JobId, JobService, JobState, ProjectService, ServiceError, SettingsService,
    TICKS_PER_SECOND, TimelineCommandDto, TimelineDto, TimelineService,
};
use futures_util::StreamExt;
use uuid::Uuid;

pub async fn check<S>(services: &S, project_with_clip: Uuid, finished_job: JobId)
where
    S: ProjectService + TimelineService + JobService + SettingsService + EventStream,
{
    projects(services).await;
    timeline(services, project_with_clip).await;
    jobs(services, finished_job).await;
    settings(services).await;
}

fn is_missing<T>(result: &Result<T, ServiceError>) -> bool {
    matches!(result, Err(ServiceError::NotFound { .. }))
}

async fn projects(services: &impl ProjectService) {
    let blank = services.create("  ".into()).await;
    assert!(matches!(blank, Err(ServiceError::Invalid { .. })));
    let created = services.create("Contrato".into()).await.unwrap();
    assert!(services.list().await.unwrap().contains(&created));
}

fn clip_count(timeline: &TimelineDto) -> usize {
    timeline.tracks.iter().map(|track| track.clips.len()).sum()
}

async fn timeline<S: TimelineService + EventStream>(services: &S, project: Uuid) {
    assert!(is_missing(&services.snapshot(Uuid::now_v7()).await));
    let before = services.snapshot(project).await.unwrap();
    let first = &before.tracks[0].clips[0];
    let split = TimelineCommandDto::Split {
        clip: first.id,
        at_ticks: first.start_ticks + TICKS_PER_SECOND,
    };
    let mut events = services.subscribe();
    let after = services
        .apply(project, before.revision, vec![split.clone()])
        .await
        .unwrap();
    assert!(after.revision > before.revision && after.can_undo && !after.can_redo);
    assert!(clip_count(&after) > clip_count(&before));
    assert_eq!(
        services.apply(project, before.revision, vec![split]).await,
        Err(ServiceError::Conflict {
            current_revision: after.revision
        })
    );
    let undone = services.undo(project).await.unwrap();
    assert_eq!(undone.tracks, before.tracks);
    assert!(undone.revision > after.revision && undone.can_redo);
    let redone = services.redo(project).await.unwrap();
    assert_eq!(redone.tracks, after.tracks);

    let mut last = None;
    for expected in [after.revision, undone.revision, redone.revision] {
        let event = events.next().await.unwrap();
        assert_eq!(event.version, CONTRACT_VERSION);
        assert!(last.is_none_or(|last| event.sequence > last));
        last = Some(event.sequence);
        assert_eq!(
            event.event,
            IntegrationEvent::TimelineChanged {
                project_id: project,
                revision: expected
            }
        );
    }

    let unknown = TimelineCommandDto::RemoveClips {
        clips: vec![Uuid::now_v7()],
        ripple: false,
    };
    let rejected = services
        .apply(project, redone.revision, vec![unknown])
        .await;
    assert!(matches!(rejected, Err(ServiceError::Invalid { .. })));
    assert_eq!(services.snapshot(project).await.unwrap(), redone);
}

async fn jobs(services: &impl JobService, finished: JobId) {
    let unknown = JobId(Uuid::now_v7());
    assert!(is_missing(&services.status(unknown).await));
    assert!(is_missing(&services.cancel(unknown).await));
    assert!(is_missing(&services.watch(unknown).await));
    let status = services.status(finished).await.unwrap();
    assert!(matches!(status.state, JobState::Succeeded { .. }));
    let mut updates = services.watch(finished).await.unwrap();
    assert_eq!(updates.next().await, Some(status.clone()));
    services.cancel(finished).await.unwrap();
    assert_eq!(services.status(finished).await.unwrap(), status);
}

async fn settings(services: &impl SettingsService) {
    assert!(!services.cloud_consent().await.unwrap());
    services.set_cloud_consent(true).await.unwrap();
    assert!(services.cloud_consent().await.unwrap());
    let profile = EditorialProfileDto {
        goals: vec!["Vender".into()],
        ..EditorialProfileDto::default()
    };
    services.save_profile(profile.clone()).await.unwrap();
    assert_eq!(services.profile().await.unwrap(), Some(profile));
    let chosen = AiSettingsDto {
        drafts: Some(AiModelDto {
            connection: AiConnectionDto::ClaudePlan,
            model: "sonnet".into(),
        }),
        changes: None,
        posts: None,
    };
    services.save_ai_settings(chosen.clone()).await.unwrap();
    assert_eq!(services.ai_settings().await.unwrap(), chosen);
}
