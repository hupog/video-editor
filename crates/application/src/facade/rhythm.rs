use super::{Core, Shared, blocking, view};
use crate::fillers::{Cleaned, cleaned};
use crate::mapping::{self, invalid};
use crate::rhythm::{Beats, Chosen, on_beat};
use async_trait::async_trait;
use contracts::{
    BeatsDto, FoundPausesDto, PausesDto, Result, RhythmService, ServiceError, TimelineDto,
};
use domain::{
    Analyses, Asset, AssetId, CancelFlag, ClipId, EditCommand, Origin, ProjectId, Revision,
    SequenceId, TimeCode, Timeline,
};
use std::collections::hash_map::Entry;
use std::sync::{Arc, MutexGuard, PoisonError};
use uuid::Uuid;

struct Seen {
    timeline: Arc<Timeline>,
    scope: Option<SequenceId>,
    revision: Revision,
    clips: Vec<ClipId>,
}

impl Shared {
    fn remembered(&self) -> MutexGuard<'_, Beats> {
        self.beats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn known_beats(&self, asset: AssetId) -> Result<Option<Vec<TimeCode>>> {
        let stored = self
            .ports
            .projects
            .analysis(asset)
            .map_err(mapping::storage("asset"))?
            .and_then(|analysis| analysis.beats);
        Ok(stored.or_else(|| self.remembered().get(&asset).cloned()))
    }

    pub(super) fn measured_beats(
        &self,
        asset: &Asset,
        cancel: &CancelFlag,
    ) -> Result<Vec<TimeCode>> {
        if let Some(known) = self.known_beats(asset.id)? {
            return Ok(known);
        }
        let found = self
            .ports
            .analyzer
            .beats(asset, cancel)
            .map_err(mapping::media)?;
        let storage = || mapping::storage("asset");
        let projects = &self.ports.projects;
        if let Some(mut analysis) = projects.analysis(asset.id).map_err(storage())? {
            analysis.beats = Some(found.clone());
            projects
                .save_analysis(asset.id, &analysis)
                .map_err(storage())?;
        } else {
            self.remembered().insert(asset.id, found.clone());
        }
        Ok(found)
    }

    pub(super) fn measure_music(&self, id: ProjectId) -> Result<()> {
        for asset in self.assets(id)? {
            let facts = asset.facts();
            if facts.has_audio
                && !facts.has_video
                && let Err(error) = self.measured_beats(&asset, &CancelFlag::default())
            {
                tracing::warn!(%error, "the beats of a sound were not found");
            }
        }
        Ok(())
    }

    fn seen(&self, id: ProjectId, clips: &[Uuid]) -> Result<Seen> {
        let clips: Vec<_> = clips.iter().copied().map(ClipId::from_uuid).collect();
        let shown = self.scope(id);
        self.with_history(id, |history| {
            let whole = history.timeline();
            let scope = clips
                .first()
                .map_or(shown, |clip| whole.sequence_with(*clip));
            let timeline = view(history, scope);
            if clips.iter().any(|clip| timeline.clip(*clip).is_none()) {
                return Err(ServiceError::NotFound {
                    entity: "clip".into(),
                });
            }
            Ok(Seen {
                timeline,
                scope,
                revision: history.revision(),
                clips,
            })
        })
    }

    fn cut_on_beat(&self, id: ProjectId, clips: &[Uuid]) -> Result<Arc<TimelineDto>> {
        let seen = self.seen(id, clips)?;
        let assets = self.assets(id)?;
        let mut beats = Beats::new();
        for (_, music) in domain::music(&seen.timeline) {
            let Some(asset) = assets.iter().find(|asset| asset.id == music) else {
                continue;
            };
            if let Entry::Vacant(place) = beats.entry(music) {
                place.insert(self.measured_beats(asset, &CancelFlag::default())?);
            }
        }
        let commands = on_beat(
            &seen.timeline,
            &Chosen::new(&seen.timeline, &seen.clips),
            &beats,
            &self.transcripts(&assets)?,
            &super::catalog(&assets),
        )
        .map_err(invalid)?;
        self.keep(id, &seen, commands)
    }

    fn keep(
        &self,
        id: ProjectId,
        seen: &Seen,
        commands: Vec<EditCommand>,
    ) -> Result<Arc<TimelineDto>> {
        let commands = EditCommand::inside(seen.scope, commands);
        self.edit(id, seen.revision, &commands, Origin::User)
    }

    fn pauses(&self, id: ProjectId, seen: &Seen, pauses: PausesDto) -> Result<Cleaned> {
        let assets = self.assets(id)?;
        let mut analyses = Analyses::new();
        for asset in &assets {
            let known = self.ports.projects.analysis(asset.id);
            let known = known.map_err(mapping::storage("asset"))?;
            analyses.extend(known.map(|known| (asset.id, known)));
        }
        Ok(cleaned(
            &seen.timeline,
            &Chosen::new(&seen.timeline, &seen.clips),
            pauses,
            &analyses,
            &super::catalog(&assets),
        ))
    }

    fn remove_pauses(
        &self,
        id: ProjectId,
        expected: Revision,
        clips: &[Uuid],
        pauses: PausesDto,
    ) -> Result<Arc<TimelineDto>> {
        let seen = self.seen(id, clips)?;
        if seen.revision != expected {
            return Err(ServiceError::Conflict {
                current_revision: seen.revision.0,
            });
        }
        let found = self.pauses(id, &seen, pauses)?;
        if found.cuts.is_empty() {
            return Err(invalid("no filler words or long silences"));
        }
        self.keep(id, &seen, found.commands)
    }
}

pub(super) async fn measure_music(shared: &Arc<Shared>, id: ProjectId) -> Result<()> {
    let shared = Arc::clone(shared);
    blocking(move || shared.measure_music(id)).await
}

#[async_trait]
impl RhythmService for Core {
    async fn beats(&self, project: Uuid, asset: Uuid) -> Result<BeatsDto> {
        let asset = self.shared.asset(project, asset)?;
        let shared = Arc::clone(&self.shared);
        let _permit = self.shared.waveforms.acquire().await;
        let found = blocking(move || shared.measured_beats(&asset, &CancelFlag::default())).await?;
        Ok(BeatsDto {
            tempo: domain::tempo(&found),
            at_ticks: found.into_iter().map(TimeCode::ticks).collect(),
        })
    }

    async fn cut_on_beat(&self, project: Uuid, clips: Vec<Uuid>) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.cut_on_beat(ProjectId::from_uuid(project), &clips)).await
    }

    async fn find_pauses(
        &self,
        project: Uuid,
        clips: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Result<FoundPausesDto> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        blocking(move || {
            let seen = shared.seen(id, &clips)?;
            Ok(FoundPausesDto {
                revision: seen.revision.0,
                cuts: shared.pauses(id, &seen, pauses)?.cuts,
            })
        })
        .await
    }

    async fn remove_pauses(
        &self,
        project: Uuid,
        expected_revision: u64,
        clips: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        let expected = Revision(expected_revision);
        blocking(move || shared.remove_pauses(id, expected, &clips, pauses)).await
    }
}
