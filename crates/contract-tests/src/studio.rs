use crate::fake::{FakeServices, missing};
use crate::toolbox::Tools;
use async_trait::async_trait;
use contracts::{
    AiEditService, AiRequestDto, AnalysisDto, AnalysisService, AssetDto, BriefDto, CreditDto,
    DictationService, ExampleDto, ExportDto, ExportService, FileFormatDto, ImportEditDto, JobId,
    JobKind, JobOutcome, JobState, LanguageDto, LimitDto, MediaLibraryService, MomentDto,
    MontageDto, MontageService, PausesDto, PlatformDto, PlaybackService, PlaybackStateDto, PostDto,
    PostService, ProjectSummary, Result, TICKS_PER_SECOND, ThumbnailDto, TimelineDto,
    TimelineService, VersionDto, VoiceScriptDto, VoiceService, WebItemDto, WebMediaService,
    WebPageDto, WebQueryDto,
};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
pub struct Studio {
    pub assets: Mutex<Vec<AssetDto>>,
    pub briefs: Mutex<Vec<String>>,
    pub exports: Mutex<Vec<ExportDto>>,
    pub examples: Mutex<Vec<ExampleDto>>,
    pub posts: Mutex<Vec<PostDto>>,
    pub playback: Mutex<PlaybackStateDto>,
    pub tools: Mutex<Tools>,
    pub cleaned: Mutex<Vec<(usize, PausesDto)>>,
    pub montage: Mutex<Vec<MontageDto>>,
    pub versions: Mutex<Vec<VersionDto>>,
    pub edits: Mutex<Vec<ImportEditDto>>,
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
            .map(|path| {
                (
                    Path::new(&path).extension().is_some_and(|own| own == "png"),
                    path,
                )
            })
            .map(|(is_picture, path)| AssetDto {
                id: Uuid::now_v7(),
                path,
                duration_ticks: (!is_picture).then_some(10 * TICKS_PER_SECOND),
                width: 1920,
                height: 1080,
                has_video: true,
                has_audio: !is_picture,
                analyzed: true,
                available: true,
                credit: None,
            })
            .collect();
        let assets = imported.iter().map(|asset| asset.id).collect();
        self.studio.assets.lock().unwrap().extend(imported);
        self.state().job.kind = JobKind::Import;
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
impl PostService for FakeServices {
    async fn write_post(
        &self,
        project: Uuid,
        platform: PlatformDto,
        language: LanguageDto,
    ) -> Result<JobId> {
        let post = PostDto {
            title: "Cierra antes".into(),
            description: "Así lo hace Laura.".into(),
            hashtags: vec!["finanzas".into()],
            ..PostDto::empty(platform, language)
        };
        self.save_post(project, post.clone()).await?;
        Ok(self.finish(JobOutcome::PostWritten { post }))
    }

    async fn posts(&self, _: Uuid) -> Result<Vec<PostDto>> {
        Ok(self.studio.posts.lock().unwrap().clone())
    }

    async fn save_post(&self, _: Uuid, post: PostDto) -> Result<()> {
        let mut posts = self.studio.posts.lock().unwrap();
        posts.retain(|known| known.platform != post.platform);
        posts.push(post);
        Ok(())
    }
}

#[async_trait]
impl ExportService for FakeServices {
    async fn export(&self, project: Uuid, options: ExportDto) -> Result<JobId> {
        self.studio.examples.lock().unwrap().push(ExampleDto {
            id: project,
            name: "Demo".into(),
            brief: String::new(),
            is_project: true,
            seconds: 5.0,
            shots: 1,
            shot_seconds: 5.0,
            cuts_per_minute: 0.0,
            captions: None,
            titles: None,
            transitions: None,
            words_per_minute: None,
            tempo: None,
            rating: None,
        });
        let paths = vec![options.output.clone()];
        self.studio.exports.lock().unwrap().push(options);
        Ok(self.finish(JobOutcome::Exported { paths }))
    }

    async fn export_formats(&self) -> Result<Vec<FileFormatDto>> {
        let missing = [FileFormatDto::H265TenBits];
        let works = |format: &FileFormatDto| !missing.contains(format);
        Ok(FileFormatDto::ALL.into_iter().filter(works).collect())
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
