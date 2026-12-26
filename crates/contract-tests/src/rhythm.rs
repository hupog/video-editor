use crate::fake::FakeServices;
use async_trait::async_trait;
use contracts::{
    BeatsDto, FoundPausesDto, PauseCutDto, PausesDto, Result, RhythmService, TICKS_PER_SECOND,
    TimelineDto, TimelineService,
};
use std::sync::Arc;
use uuid::Uuid;

#[async_trait]
impl RhythmService for FakeServices {
    async fn beats(&self, _: Uuid, _: Uuid) -> Result<BeatsDto> {
        Ok(BeatsDto {
            tempo: Some(120.0),
            at_ticks: (0..20).map(|beat| beat * TICKS_PER_SECOND / 2).collect(),
        })
    }

    async fn cut_on_beat(&self, project: Uuid, _: Vec<Uuid>) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn find_pauses(
        &self,
        project: Uuid,
        _: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Result<FoundPausesDto> {
        let filler = PauseCutDto {
            at_ticks: TICKS_PER_SECOND,
            duration_ticks: TICKS_PER_SECOND / 2,
            fillers: vec!["eh".into()],
            silence: false,
        };
        let silence = PauseCutDto {
            at_ticks: 3 * TICKS_PER_SECOND,
            duration_ticks: TICKS_PER_SECOND,
            fillers: Vec::new(),
            silence: true,
        };
        let wanted = [(pauses.fillers, filler), (pauses.silences, silence)];
        Ok(FoundPausesDto {
            revision: self.snapshot(project).await?.revision,
            cuts: wanted
                .into_iter()
                .filter(|(wanted, _)| *wanted)
                .map(|(_, cut)| cut)
                .collect(),
        })
    }

    async fn remove_pauses(
        &self,
        project: Uuid,
        _: u64,
        clips: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Result<Arc<TimelineDto>> {
        let removed = (clips.len(), pauses);
        self.studio.cleaned.lock().unwrap().push(removed);
        self.snapshot(project).await
    }
}
