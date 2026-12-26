use crate::fake::{FakeServices, missing};
use async_trait::async_trait;
use contracts::{
    AiEditService, AiRequestDto, AnalysisDto, AnalysisService, AssetDto, BriefDto, CreditDto,
    DictationService, ExportDto, ExportService, JobId, JobOutcome, JobState, LimitDto,
    MediaLibraryService, MomentDto, MontageDto, MontageService, PlaybackService, PlaybackStateDto,
    ProjectSummary, Result, TICKS_PER_SECOND, ThumbnailDto, TimelineDto, TimelineService,
    VersionDto, VoiceScriptDto, VoiceService, WebItemDto, WebMediaService, WebPageDto, WebQueryDto,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
pub struct Studio {
    pub assets: Mutex<Vec<AssetDto>>,
    pub briefs: Mutex<Vec<String>>,
    pub exports: Mutex<Vec<ExportDto>>,
    pub playback: Mutex<PlaybackStateDto>,
    pub montage: Mutex<Vec<MontageDto>>,
    pub versions: Mutex<Vec<VersionDto>>,
}

impl FakeServices {
    fn finish(&self, outcome: JobOutcome) -> JobId {
        self.state().job.state = JobState::Succeeded { outcome };
        self.job
    }

    fn edited(&self, summary: String) -> JobId {
        self.studio.briefs.lock().unwrap().push(summary.clone());
        let revision = self.state().timeline.revision;
        self.finish(JobOutcome::TimelineEdited { revision, summary })
    }
}

#[async_trait]
impl MediaLibraryService for FakeServices {
    async fn import(&self, _: Uuid, paths: Vec<String>) -> Result<JobId> {
        let imported: Vec<_> = paths
            .into_iter()
            .map(|path| AssetDto {
                id: Uuid::now_v7(),
                path,
                duration_ticks: Some(10 * TICKS_PER_SECOND),
                width: 1920,
                height: 1080,
                has_video: true,
                has_audio: true,
                analyzed: true,
                available: true,
                credit: None,
            })
            .collect();
        let assets = imported.iter().map(|asset| asset.id).collect();
        self.studio.assets.lock().unwrap().extend(imported);
        Ok(self.finish(JobOutcome::AssetsImported { assets }))
    }

    async fn assets(&self, _: Uuid) -> Result<Vec<AssetDto>> {
        Ok(self.studio.assets.lock().unwrap().clone())
    }

    async fn thumbnail(&self, _: Uuid, _: Uuid, _: i64) -> Result<ThumbnailDto> {
        Err(missing("thumbnail"))
    }

    async fn prepare_preview(&self, _: Uuid, _: Uuid) -> Result<Option<JobId>> {
        Ok(None)
    }

    async fn waveform(&self, _: Uuid, _: Uuid) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

impl PlaybackService for FakeServices {
    fn open(&self, _: Uuid) -> Result<()> {
        Ok(())
    }

    fn open_source(&self, _: Uuid, _: Uuid) -> Result<()> {
        Ok(())
    }

    fn open_nested(&self, _: Uuid, _: Uuid) -> Result<()> {
        Ok(())
    }

    fn play(&self) {
        self.studio.playback.lock().unwrap().playing = true;
    }

    fn pause(&self) {
        self.studio.playback.lock().unwrap().playing = false;
    }

    fn seek(&self, ticks: i64) {
        self.studio.playback.lock().unwrap().position_ticks = ticks;
    }

    fn state(&self) -> PlaybackStateDto {
        *self.studio.playback.lock().unwrap()
    }
}

#[async_trait]
impl AnalysisService for FakeServices {
    async fn analyze(&self, _: Uuid, asset: Uuid) -> Result<JobId> {
        Ok(self.finish(JobOutcome::AssetAnalyzed { asset }))
    }

    async fn analysis(&self, _: Uuid) -> Result<AnalysisDto> {
        Err(missing("analysis"))
    }
}

#[async_trait]
impl AiEditService for FakeServices {
    async fn generate_draft(&self, _: Uuid, brief: BriefDto) -> Result<JobId> {
        Ok(self.edited(brief.text))
    }

    async fn refine(&self, _: Uuid, request: String) -> Result<JobId> {
        Ok(self.edited(request))
    }

    async fn write_script(&self, _: Uuid, _: BriefDto) -> Result<JobId> {
        let voice = VoiceScriptDto::default();
        Ok(self.finish(JobOutcome::ScriptWritten { voice }))
    }

    async fn preview_outbound(&self, _: Uuid, _: AiRequestDto) -> Result<String> {
        Ok(String::new())
    }
}

#[async_trait]
impl ExportService for FakeServices {
    async fn export(&self, _: Uuid, options: ExportDto) -> Result<JobId> {
        let paths = vec![options.output.clone()];
        self.studio.exports.lock().unwrap().push(options);
        Ok(self.finish(JobOutcome::Exported { paths }))
    }
}

#[async_trait]
impl DictationService for FakeServices {
    async fn start_dictation(&self) -> Result<()> {
        Ok(())
    }

    async fn finish_dictation(&self) -> Result<String> {
        Ok(String::new())
    }

    async fn cancel_dictation(&self) {}
}

#[async_trait]
impl VoiceService for FakeServices {
    async fn voice_script(&self, _: Uuid) -> Result<VoiceScriptDto> {
        Ok(VoiceScriptDto::default())
    }

    async fn save_voice_script(&self, _: Uuid, _: VoiceScriptDto) -> Result<()> {
        Ok(())
    }

    async fn attach_voice(&self, _: Uuid, _: String, _: i64) -> Result<JobId> {
        Err(missing("voice"))
    }
}

#[async_trait]
impl WebMediaService for FakeServices {
    async fn search_web(&self, _: WebQueryDto) -> Result<WebPageDto> {
        Err(missing("page"))
    }

    async fn web_picture(&self, _: String) -> Result<Vec<u8>> {
        Err(missing("picture"))
    }

    async fn add_from_web(&self, _: Uuid, _: WebItemDto) -> Result<JobId> {
        Err(missing("item"))
    }

    async fn credits(&self, _: Uuid) -> Result<Vec<CreditDto>> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl MontageService for FakeServices {
    async fn split_scenes(&self, project: Uuid, _: Uuid) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn source_moment(&self, _: Uuid, _: Uuid, _: i64) -> Result<MomentDto> {
        Err(missing("source"))
    }

    async fn moments_of(&self, _: Uuid, _: Uuid, _: i64) -> Result<Vec<MomentDto>> {
        Ok(Vec::new())
    }

    async fn refine_within(&self, _: Uuid, request: String, _: LimitDto) -> Result<JobId> {
        Ok(self.edited(request))
    }

    async fn versions(&self, _: Uuid) -> Result<Vec<VersionDto>> {
        Ok(self.studio.versions.lock().unwrap().clone())
    }

    async fn save_version(&self, project: Uuid, name: String) -> Result<VersionDto> {
        let timeline = self.snapshot(project).await?;
        let version = VersionDto {
            id: Uuid::now_v7(),
            name,
            saved_ms: 0,
            duration_ticks: timeline.duration_ticks,
            clips: timeline.tracks.iter().map(|track| track.clips.len()).sum(),
        };
        self.studio.versions.lock().unwrap().push(version.clone());
        Ok(version)
    }

    async fn open_version(&self, project: Uuid, _: Uuid) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn forget_version(&self, _: Uuid, version: Uuid) -> Result<()> {
        let mut versions = self.studio.versions.lock().unwrap();
        versions.retain(|known| known.id != version);
        Ok(())
    }

    async fn duplicate(&self, project: Uuid, name: String) -> Result<ProjectSummary> {
        let mut state = self.known(project)?;
        let copy = ProjectSummary {
            id: Uuid::now_v7(),
            name,
        };
        state.projects.push(copy.clone());
        Ok(copy)
    }
}
