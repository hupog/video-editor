use crate::studio::Studio;
use crate::support::Storeroom;
use async_trait::async_trait;
use contracts::{
    AiConnectionDto, AiModelDto, AiSettingsDto, BoxStream, BrandFileDto, BrandFileKindDto,
    BrandKitDto, BrandService, CONTRACT_VERSION, ClipDto, ClipKind, ColorDto, ColorLookDto,
    ColorService, ColorSourceDto, CompareDto, EditorialProfileDto, EffectPresetDto,
    EffectPresetService, EventEnvelope, EventStream, ExampleDto, ExampleService, HabitDto,
    IntegrationEvent, JobId, JobKind, JobOutcome, JobService, JobState, JobStatusDto, LookDto,
    PreferenceDto, ProjectService, ProjectSummary, RatingDto, Result, ServiceError,
    SettingsService, StillDto, TICKS_PER_SECOND, TextStyleDto, TimelineCommandDto, TimelineDto,
    TimelineService, ToneDto, TrackDto, TrackType, VolumeDto,
};
use futures_util::StreamExt;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;

pub(crate) struct State {
    pub(crate) projects: Vec<ProjectSummary>,
    pub(crate) timeline: TimelineDto,
    done: Vec<Vec<TrackDto>>,
    undone: Vec<Vec<TrackDto>>,
    pub(crate) job: JobStatusDto,
    profile: Option<EditorialProfileDto>,
    consent: bool,
    brand: BrandKitDto,
    ai: AiSettingsDto,
    sequence: u64,
}

pub struct FakeServices {
    pub project: Uuid,
    pub job: JobId,
    pub studio: Studio,
    pub storeroom: Storeroom,
    state: Mutex<State>,
    events: broadcast::Sender<EventEnvelope>,
}

impl Default for FakeServices {
    fn default() -> Self {
        let project = Uuid::now_v7();
        let job = JobId(Uuid::now_v7());
        let clip = ClipDto {
            id: Uuid::now_v7(),
            start_ticks: 0,
            duration_ticks: 5 * TICKS_PER_SECOND,
            kind: ClipKind::Title {
                text: "Demo".into(),
            },
            link_id: None,
            disabled: false,
            speed_percent: 100.0,
            look: LookDto::default(),
            color: ColorDto::default(),
            volume: VolumeDto::default(),
            transition: None,
            lut: None,
            mask: None,
            keyframes: Vec::new(),
            effects: Vec::new(),
            blend: contracts::BlendDto::Normal,
            details: contracts::ClipDetailsDto::default(),
            color_steps: Vec::new(),
            camera: contracts::CameraLogDto::None,
            graphic: contracts::GraphicDto::default(),
        };
        let timeline = TimelineDto {
            project_id: project,
            revision: 1,
            width: 1080,
            height: 1920,
            duration_ticks: clip.duration_ticks,
            tracks: vec![TrackDto {
                id: Uuid::now_v7(),
                kind: TrackType::Video,
                name: "V1".into(),
                locked: false,
                muted: false,
                solo: false,
                hidden: false,
                gain_db: 0.0,
                effects: contracts::SoundEffectsDto::default(),
                clips: vec![clip],
            }],
            can_undo: false,
            can_redo: false,
            frame_ticks: TICKS_PER_SECOND / 30,
            markers: Vec::new(),
            text_style: TextStyleDto::default(),
            is_branded: true,
            has_brand_clips: false,
            missing_font: None,
            nested: Vec::new(),
        };
        Self {
            project,
            job,
            studio: Studio::default(),
            storeroom: Storeroom::default(),
            events: broadcast::channel(64).0,
            state: Mutex::new(State {
                projects: vec![ProjectSummary {
                    id: project,
                    name: "Demo".into(),
                }],
                timeline,
                done: Vec::new(),
                undone: Vec::new(),
                job: JobStatusDto {
                    id: job,
                    kind: JobKind::Draft,
                    state: JobState::Succeeded {
                        outcome: JobOutcome::TimelineEdited {
                            revision: 1,
                            summary: "Demo".into(),
                        },
                    },
                },
                profile: None,
                consent: false,
                brand: BrandKitDto::default(),
                ai: AiSettingsDto::default(),
                sequence: 0,
            }),
        }
    }
}

pub(crate) fn missing(entity: &str) -> ServiceError {
    ServiceError::NotFound {
        entity: entity.into(),
    }
}

fn invalid(reason: &str) -> ServiceError {
    ServiceError::Invalid {
        reason: reason.into(),
    }
}

fn edit(tracks: &mut [TrackDto], command: TimelineCommandDto) -> Result<()> {
    match command {
        TimelineCommandDto::Split { clip, at_ticks } => {
            for track in tracks {
                if let Some(index) = track.clips.iter().position(|found| found.id == clip) {
                    let left = &mut track.clips[index];
                    let length = at_ticks - left.start_ticks;
                    if length <= 0 || length >= left.duration_ticks {
                        return Err(invalid("the cut must be inside the clip"));
                    }
                    let mut right = left.clone();
                    right.id = Uuid::now_v7();
                    right.start_ticks = at_ticks;
                    right.duration_ticks -= length;
                    left.duration_ticks = length;
                    track.clips.insert(index + 1, right);
                    return Ok(());
                }
            }
            Err(invalid("unknown clip"))
        }
        TimelineCommandDto::RemoveClips { clips, .. } => {
            let known = |id: &Uuid| {
                tracks
                    .iter()
                    .any(|track| track.clips.iter().any(|clip| clip.id == *id))
            };
            if !clips.iter().all(known) {
                return Err(invalid("unknown clip"));
            }
            for track in tracks {
                track.clips.retain(|clip| !clips.contains(&clip.id));
            }
            Ok(())
        }
        TimelineCommandDto::PlaceSticker {
            asset,
            at_ticks,
            duration_ticks,
        } => {
            let clip = tracks.iter().flat_map(|track| &track.clips).next();
            let clip = ClipDto {
                id: Uuid::now_v7(),
                start_ticks: at_ticks,
                duration_ticks,
                kind: ClipKind::Asset {
                    asset_id: asset,
                    source_start_ticks: 0,
                },
                ..clip.cloned().ok_or_else(|| invalid("empty"))?
            };
            tracks[0].clips.push(clip);
            Ok(())
        }
        TimelineCommandDto::Unnest { clip } => {
            for track in tracks {
                track.clips.retain(|own| own.id != clip);
            }
            Ok(())
        }
        _ => Err(invalid("the fake only splits and removes clips")),
    }
}

impl FakeServices {
    pub fn show(&self, timeline: TimelineDto) {
        self.state().timeline = timeline;
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn known(&self, project: Uuid) -> Result<MutexGuard<'_, State>> {
        let state = self.state();
        if state.projects.iter().any(|known| known.id == project) {
            Ok(state)
        } else {
            Err(missing("project"))
        }
    }

    fn changed(&self, state: &mut State) -> Arc<TimelineDto> {
        state.timeline.revision += 1;
        state.timeline.can_undo = !state.done.is_empty();
        state.timeline.can_redo = !state.undone.is_empty();
        state.sequence += 1;
        if self.events.receiver_count() > 0 {
            self.events
                .send(EventEnvelope {
                    version: CONTRACT_VERSION,
                    sequence: state.sequence,
                    timestamp_ms: 0,
                    event: IntegrationEvent::TimelineChanged {
                        project_id: self.project,
                        revision: state.timeline.revision,
                    },
                })
                .unwrap();
        }
        Arc::new(state.timeline.clone())
    }
}

#[async_trait]
impl ProjectService for FakeServices {
    async fn create(&self, name: String) -> Result<ProjectSummary> {
        if name.trim().is_empty() {
            return Err(invalid("the project needs a name"));
        }
        let project = ProjectSummary {
            id: Uuid::now_v7(),
            name,
        };
        self.state().projects.push(project.clone());
        Ok(project)
    }

    async fn list(&self) -> Result<Vec<ProjectSummary>> {
        Ok(self.state().projects.clone())
    }
}

#[async_trait]
impl TimelineService for FakeServices {
    async fn snapshot(&self, project: Uuid) -> Result<Arc<TimelineDto>> {
        Ok(Arc::new(self.known(project)?.timeline.clone()))
    }

    async fn apply(
        &self,
        project: Uuid,
        expected_revision: u64,
        commands: Vec<TimelineCommandDto>,
    ) -> Result<Arc<TimelineDto>> {
        let mut state = self.known(project)?;
        if state.timeline.revision != expected_revision {
            return Err(ServiceError::Conflict {
                current_revision: state.timeline.revision,
            });
        }
        let mut tracks = state.timeline.tracks.clone();
        for command in commands {
            if let TimelineCommandDto::Montage { edit } = command {
                self.studio.montage.lock().unwrap().push(edit);
                continue;
            }
            if let TimelineCommandDto::SetCanvas {
                width,
                height,
                frame_rate,
            } = command
            {
                let timeline = &mut state.timeline;
                (timeline.width, timeline.height) = (width, height);
                let frame = frame_rate.map(contracts::FrameRateDto::frame_ticks);
                timeline.frame_ticks = frame.unwrap_or(timeline.frame_ticks);
                continue;
            }
            edit(&mut tracks, command)?;
        }
        let before = std::mem::replace(&mut state.timeline.tracks, tracks);
        state.done.push(before);
        state.undone.clear();
        Ok(self.changed(&mut state))
    }

    async fn follow_face(&self, project: Uuid, _: Uuid) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn create_multicam(&self, project: Uuid, _: Vec<Uuid>) -> Result<JobId> {
        self.known(project).map(|_| self.job)
    }

    async fn stabilise(&self, project: Uuid, _: Uuid, _: f32) -> Result<JobId> {
        self.known(project).map(|_| self.job)
    }

    async fn mask_face(&self, project: Uuid, _: Uuid) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn copy(&self, project: Uuid, clips: Vec<Uuid>) -> Result<String> {
        let state = self.known(project)?;
        let known = |id: &Uuid| {
            let mut clips = state.timeline.tracks.iter().flat_map(|track| &track.clips);
            clips.any(|clip| clip.id == *id)
        };
        if !clips.iter().all(known) {
            return Err(invalid("unknown clip"));
        }
        Ok(clips
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<_>>()
            .join(" "))
    }

    async fn undo(&self, project: Uuid) -> Result<Arc<TimelineDto>> {
        let mut state = self.known(project)?;
        let Some(before) = state.done.pop() else {
            return Ok(Arc::new(state.timeline.clone()));
        };
        let after = std::mem::replace(&mut state.timeline.tracks, before);
        state.undone.push(after);
        Ok(self.changed(&mut state))
    }

    async fn redo(&self, project: Uuid) -> Result<Arc<TimelineDto>> {
        let mut state = self.known(project)?;
        let Some(after) = state.undone.pop() else {
            return Ok(Arc::new(state.timeline.clone()));
        };
        let before = std::mem::replace(&mut state.timeline.tracks, after);
        state.done.push(before);
        Ok(self.changed(&mut state))
    }
}

#[async_trait]
impl ExampleService for FakeServices {
    async fn examples(&self) -> Result<Vec<ExampleDto>> {
        Ok(self.studio.examples.lock().unwrap().clone())
    }

    async fn add_example(&self, _: String) -> Result<JobId> {
        Ok(self.job)
    }

    async fn forget_example(&self, _: Uuid) -> Result<()> {
        Err(missing("example"))
    }

    async fn rate_example(&self, id: Uuid, rating: Option<RatingDto>) -> Result<()> {
        let mut known = self.studio.examples.lock().unwrap();
        let example = known.iter_mut().find(|example| example.id == id);
        example.ok_or_else(|| missing("example"))?.rating = rating;
        Ok(())
    }
}

#[async_trait]
impl EffectPresetService for FakeServices {
    async fn effect_presets(&self) -> Result<Vec<EffectPresetDto>> {
        Ok(Vec::new())
    }

    async fn save_effect_preset(&self, _: Uuid, _: Uuid, _: String) -> Result<()> {
        Ok(())
    }

    async fn forget_effect_preset(&self, _: String) -> Result<()> {
        Err(missing("effects"))
    }
}

#[async_trait]
impl ColorService for FakeServices {
    async fn color_looks(&self) -> Result<Vec<ColorLookDto>> {
        Ok(Vec::new())
    }

    async fn save_color_look(&self, _: Uuid, _: Uuid, _: String) -> Result<()> {
        Ok(())
    }

    async fn forget_color_look(&self, _: String) -> Result<()> {
        Err(missing("color look"))
    }

    async fn tone_at(&self, _: Uuid, _: Uuid, _: Uuid, _: i64, _: [f32; 2]) -> Result<ToneDto> {
        Ok(ToneDto::SKIN)
    }

    async fn balance_color(&self, project: Uuid, _: Uuid, _: i64) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn match_color(
        &self,
        project: Uuid,
        _: Vec<Uuid>,
        _: ColorSourceDto,
    ) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn follow_with_step(&self, project: Uuid, _: Uuid, _: Uuid) -> Result<Arc<TimelineDto>> {
        self.snapshot(project).await
    }

    async fn stills(&self, _: Uuid) -> Result<Vec<StillDto>> {
        Ok(Vec::new())
    }

    async fn save_still(&self, _: Uuid, _: String, _: i64) -> Result<()> {
        Ok(())
    }

    async fn forget_still(&self, _: Uuid, _: String) -> Result<()> {
        Err(missing("still"))
    }

    async fn compare_color(&self, _: Uuid, _: Option<CompareDto>) -> Result<()> {
        Ok(())
    }

    fn show_tone(&self, _: Option<Uuid>) {}
}

#[async_trait]
impl JobService for FakeServices {
    async fn status(&self, job: JobId) -> Result<JobStatusDto> {
        if job == self.job {
            Ok(self.state().job.clone())
        } else {
            Err(missing("job"))
        }
    }

    async fn cancel(&self, job: JobId) -> Result<()> {
        self.status(job).await.map(|_| ())
    }

    async fn watch(&self, job: JobId) -> Result<BoxStream<JobStatusDto>> {
        let status = self.status(job).await?;
        Ok(Box::pin(futures_util::stream::iter([status])))
    }
}

#[async_trait]
impl SettingsService for FakeServices {
    async fn profile(&self) -> Result<Option<EditorialProfileDto>> {
        Ok(self.state().profile.clone())
    }

    async fn save_profile(&self, profile: EditorialProfileDto) -> Result<()> {
        self.state().profile = Some(profile);
        Ok(())
    }

    async fn cloud_consent(&self) -> Result<bool> {
        Ok(self.state().consent)
    }

    async fn set_cloud_consent(&self, granted: bool) -> Result<()> {
        self.state().consent = granted;
        Ok(())
    }

    async fn ai_settings(&self) -> Result<AiSettingsDto> {
        Ok(self.state().ai.clone())
    }

    async fn save_ai_settings(&self, settings: AiSettingsDto) -> Result<()> {
        self.state().ai = settings;
        Ok(())
    }

    async fn ai_models(&self, _: AiConnectionDto) -> Result<Vec<String>> {
        Ok(vec!["demo".into()])
    }

    async fn save_brand(&self, _: TextStyleDto) -> Result<()> {
        Ok(())
    }

    async fn preferences(&self) -> Result<Vec<PreferenceDto>> {
        Ok(Vec::new())
    }

    async fn use_preference(&self, _: HabitDto) -> Result<()> {
        Ok(())
    }

    async fn forget_preference(&self, _: HabitDto) -> Result<()> {
        Ok(())
    }

    async fn test_ai(&self, _: AiModelDto) -> Result<u64> {
        Ok(1)
    }
}

#[async_trait]
impl BrandService for FakeServices {
    async fn brand(&self) -> Result<BrandKitDto> {
        Ok(self.state().brand.clone())
    }

    async fn save_brand_kit(&self, kit: BrandKitDto) -> Result<()> {
        self.state().brand = kit;
        Ok(())
    }

    async fn add_brand_file(&self, _: BrandFileKindDto, path: String) -> Result<BrandFileDto> {
        Ok(BrandFileDto {
            name: path.clone(),
            file: path,
        })
    }

    async fn export_brand(&self, _: String) -> Result<()> {
        Ok(())
    }

    async fn import_brand(&self, _: String) -> Result<BrandKitDto> {
        self.brand().await
    }

    async fn set_branded(&self, _: Uuid, branded: bool) -> Result<Arc<TimelineDto>> {
        let mut state = self.state();
        state.timeline.is_branded = branded;
        state.timeline.revision += 1;
        Ok(Arc::new(state.timeline.clone()))
    }
}

impl EventStream for FakeServices {
    fn subscribe(&self) -> BoxStream<EventEnvelope> {
        Box::pin(
            BroadcastStream::new(self.events.subscribe())
                .filter_map(|event| std::future::ready(event.ok())),
        )
    }
}
