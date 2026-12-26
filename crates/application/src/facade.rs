mod brand;
mod effects;
mod examples;
mod following;
mod montage;
mod posts;
mod rhythm;
mod subtitles;
mod support;
mod toolbox;
mod voice;
mod web;

use crate::assistant;
use crate::drafting::options::Library;
use crate::drafting::{Drafting, Limit, OnlySound, Source};
use crate::inspiration;
use crate::jobs::{JobHandle, Jobs, Lane};
use crate::manual;
use crate::mapping::{self, invalid};
use crate::masking;
use crate::multicam;
use crate::recorded::Recorded;
use crate::rhythm::Beats;
use async_trait::async_trait;
use contracts::{
    AiConnectionDto, AiEditService, AiModelDto, AiRequestDto, AiSettingsDto, AnalysisDto,
    AnalysisService, AssetDto, BoxStream, BrandService, BriefDto, CONTRACT_VERSION,
    DictationService, EditorialProfileDto, EventEnvelope, EventStream, ExampleChoiceDto, ExportDto,
    ExportService, FormatDto, HabitDto, IntegrationEvent, JobId, JobKind, JobOutcome, JobService,
    JobStatusDto, MediaLibraryService, PlatformDto, PlaybackService, PlaybackStateDto,
    PreferenceDto, Preset, ProjectService, ProjectSummary, Result, SegmentDto, ServiceError,
    SettingsService, TextStyleDto, ThumbnailDto, TimelineCommandDto, TimelineDto, TimelineService,
};
use domain::{
    AiCallLog, AiChoices, AiConnections, AiProvider, AiPurpose, Asset, AssetCatalog, AssetId,
    Brief, CancelFlag, Canvas, ClipId, Cube, Dictation, DraftRecord, EditCommand, EditError,
    Encoding, Example, ExampleRepository, ExportRequest, FaceFinder, FontReader, FrameRate, Habit,
    History, HistoryChange, LightCopies, Machine, MediaAnalyzer, MediaKind, MediaPreview,
    MediaProbe, ModelChoice, Origin, OwnFiles, PlaybackEngine, PlaybackState, Preference, Project,
    ProjectId, ProjectRepository, Revision, SequenceId, SettingsRepository, SoundMatcher, TimeCode,
    Timeline, Transform, VideoExporter, WebLibrary,
};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{Semaphore, broadcast};
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;

const FINGERPRINT_BLOCK: u64 = 1 << 20;

pub struct Ports {
    pub projects: Arc<dyn ProjectRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub probe: Arc<dyn MediaProbe>,
    pub analyzer: Arc<dyn MediaAnalyzer>,
    pub exporter: Arc<dyn VideoExporter>,
    pub ai: Arc<dyn AiConnections>,
    pub preview: Arc<dyn MediaPreview>,
    pub faces: Arc<dyn FaceFinder>,
    pub sounds: Arc<dyn SoundMatcher>,
    pub player: Option<Arc<dyn PlaybackEngine>>,
    pub dictation: Arc<dyn Dictation>,
    pub light_copies: PathBuf,
    pub examples: Arc<dyn ExampleRepository>,
    pub web: Arc<dyn WebLibrary>,
    pub web_folder: PathBuf,
    pub files: Arc<dyn OwnFiles>,
    pub light_copies_limit: u64,
    pub calls: Arc<dyn AiCallLog>,
    pub machine: Arc<dyn Machine>,
    pub fonts: Arc<dyn FontReader>,
    pub brand_folder: PathBuf,
}

pub(crate) struct Events {
    sender: broadcast::Sender<EventEnvelope>,
    sequence: AtomicU64,
}

impl Events {
    fn new() -> Self {
        Self {
            sender: broadcast::channel(256).0,
            sequence: AtomicU64::new(0),
        }
    }

    fn envelope(&self, event: IntegrationEvent) -> EventEnvelope {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        EventEnvelope {
            version: CONTRACT_VERSION,
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed),
            timestamp_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            event,
        }
    }

    pub(crate) fn publish(&self, event: IntegrationEvent) {
        if self.sender.send(self.envelope(event)).is_err() {
            tracing::trace!("no event subscribers");
        }
    }
}

#[derive(Clone, Copy)]
enum AiTask {
    Draft,
    Change,
    Script,
    Post,
}

impl From<AiTask> for AiPurpose {
    fn from(task: AiTask) -> Self {
        match task {
            AiTask::Draft => Self::Draft,
            AiTask::Change => Self::Change,
            AiTask::Script => Self::Script,
            AiTask::Post => Self::Post,
        }
    }
}

const SOCIAL_LOUDNESS: f64 = -14.0;

struct Shared {
    ports: Ports,
    open: Mutex<HashMap<ProjectId, History>>,
    events: Arc<Events>,
    shown: Mutex<Shown>,
    thumbnails: Semaphore,
    waiting_thumbnails: AtomicUsize,
    waveforms: Semaphore,
    beats: Mutex<Beats>,
    choosing: Mutex<CancelFlag>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    project: Option<ProjectId>,
    sequence: Option<SequenceId>,
    is_source: bool,
}

struct WaitingThumbnail(Arc<Shared>);

impl WaitingThumbnail {
    fn new(shared: &Arc<Shared>) -> Self {
        shared.waiting_thumbnails.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(shared))
    }
}

impl Drop for WaitingThumbnail {
    fn drop(&mut self) {
        if self.0.waiting_thumbnails.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.ports.preview.close_thumbnails();
        }
    }
}

#[derive(Clone)]
pub struct Core {
    shared: Arc<Shared>,
    jobs: Arc<Jobs>,
}

impl Core {
    pub fn new(ports: Ports) -> Self {
        let events = Arc::new(Events::new());
        Self {
            jobs: Arc::new(Jobs::new(Arc::clone(&events))),
            shared: Arc::new(Shared {
                ports,
                open: Mutex::default(),
                shown: Mutex::default(),
                thumbnails: Semaphore::new(2),
                waiting_thumbnails: AtomicUsize::new(0),
                waveforms: Semaphore::new(1),
                beats: Mutex::default(),
                choosing: Mutex::default(),
                events,
            }),
        }
    }
}

impl Shared {
    fn open(&self) -> MutexGuard<'_, HashMap<ProjectId, History>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_history<T>(
        &self,
        id: ProjectId,
        action: impl FnOnce(&mut History) -> Result<T>,
    ) -> Result<T> {
        let mut open = self.open();
        let mut history = if let Some(history) = open.remove(&id) {
            history
        } else {
            let stored = self
                .ports
                .projects
                .load(id)
                .map_err(mapping::storage("project"))?;
            History::restore(
                stored.timeline,
                stored.revision,
                stored.steps,
                stored.cursor,
            )
        };
        let before = history.revision();
        let result = action(&mut history);
        if result.is_ok() || history.revision() == before {
            open.insert(id, history);
        }
        result
    }

    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_shown(&self, id: ProjectId) -> bool {
        let shown = *self.shown();
        shown.project == Some(id) && !shown.is_source
    }

    fn scope(&self, id: ProjectId) -> Option<SequenceId> {
        let shown = *self.shown();
        shown.sequence.filter(|_| shown.project == Some(id))
    }

    fn show(&self, id: ProjectId, history: &History) -> Result<()> {
        if let Some(player) = &self.ports.player {
            let assets = self.assets(id)?;
            let light = self.light_copies(&assets);
            player.show(
                view(history, self.scope(id)),
                assets.into_iter().map(|asset| (asset.id, asset)).collect(),
                light,
            );
        }
        Ok(())
    }

    fn asset(&self, project: Uuid, asset: Uuid) -> Result<Asset> {
        self.assets(ProjectId::from_uuid(project))?
            .into_iter()
            .find(|candidate| *candidate.id.as_uuid() == asset)
            .ok_or_else(|| ServiceError::NotFound {
                entity: "asset".into(),
            })
    }

    fn transcripts(&self, assets: &[Asset]) -> Result<manual::Transcripts> {
        let mut found = HashMap::new();
        for asset in assets {
            let analysis = self
                .ports
                .projects
                .analysis(asset.id)
                .map_err(mapping::storage("asset"))?;
            if let Some(analysis) = analysis {
                found.insert(asset.id, analysis.transcript);
            }
        }
        Ok(found)
    }

    fn plan(&self, id: ProjectId, requests: Vec<TimelineCommandDto>) -> Result<Vec<EditCommand>> {
        let assets = self.assets(id)?;
        let catalog = catalog(&assets);
        let base = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let transcripts = if requests.iter().any(speaks) {
            self.transcripts(&assets)?
        } else {
            HashMap::new()
        };
        let mut draft = Timeline::clone(&base);
        let mut commands = Vec::new();
        for request in requests {
            let next = manual::commands(request, &draft, &assets, &transcripts)?;
            draft =
                domain::apply(&draft, &next, &catalog).map_err(|error| mapping::edit(&error))?;
            commands.extend(next);
        }
        Ok(commands)
    }

    fn follow_face(&self, id: ProjectId, clip: Uuid) -> Result<Arc<TimelineDto>> {
        let clip = ClipId::from_uuid(clip);
        let (scope, timeline) = self.around(id, clip)?;
        let framed = manual::framed_on_face(
            &timeline,
            clip,
            &self.assets(id)?,
            self.ports.faces.as_ref(),
            &CancelFlag::default(),
        )?
        .ok_or_else(|| invalid("no face was found"))?;
        let (revision, transform) = self.with_history(id, |history| {
            let timeline = view(history, scope);
            let current = &manual::find(&timeline, *clip.as_uuid())?.1.transform;
            let transform = Transform {
                x: framed.x.clone(),
                y: framed.y.clone(),
                ..current.clone()
            };
            Ok((history.revision(), transform))
        })?;
        let command = EditCommand::SetTransform { clip, transform };
        let commands = EditCommand::inside(scope, vec![command]);
        self.edit(id, revision, &commands, Origin::User)
    }

    fn around(&self, id: ProjectId, clip: ClipId) -> Result<(Option<SequenceId>, Arc<Timeline>)> {
        self.with_history(id, |history| {
            let scope = history.timeline().sequence_with(clip);
            Ok((scope, view(history, scope)))
        })
    }

    fn create_multicam(
        &self,
        id: ProjectId,
        recordings: &[Asset],
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let offsets = self
            .ports
            .sounds
            .offsets(recordings, &job.cancel, &|value| job.progress(value))
            .map_err(mapping::media)?;
        let scope = self.scope(id);
        let (revision, commands) = self.with_history(id, |history| {
            let commands = multicam::create(&view(history, scope), recordings, &offsets)?;
            Ok((history.revision(), EditCommand::inside(scope, commands)))
        })?;
        self.edit(id, revision, &commands, Origin::User)?;
        Ok(JobOutcome::MulticamCreated {
            cameras: multicam::cameras(recordings).count(),
        })
    }

    fn mask_face(&self, id: ProjectId, clip: Uuid) -> Result<Arc<TimelineDto>> {
        let (scope, timeline) = self.around(id, ClipId::from_uuid(clip))?;
        let assets = self.assets(id)?;
        let found = masking::on_face(&timeline, clip, &assets, self.ports.faces.as_ref())?;
        let (revision, command) = self.with_history(id, |history| {
            let timeline = view(history, scope);
            let current = manual::find(&timeline, clip)?.1;
            Ok((history.revision(), masking::placed(current, found)))
        })?;
        let commands = EditCommand::inside(scope, vec![command]);
        self.edit(id, revision, &commands, Origin::User)
    }

    fn save(
        &self,
        id: ProjectId,
        expected: Revision,
        history: &History,
        change: &HistoryChange,
    ) -> Result<()> {
        self.ports
            .projects
            .commit(id, expected, history.timeline(), history.cursor(), change)
            .map_err(mapping::storage("project"))?;
        let is_gone = |own| history.timeline().sequence(own).is_none();
        if self.scope(id).is_some_and(is_gone) {
            self.shown().sequence = None;
        }
        if self.is_shown(id) {
            self.show(id, history)?;
        }
        self.events.publish(IntegrationEvent::TimelineChanged {
            project_id: *id.as_uuid(),
            revision: history.revision().0,
        });
        Ok(())
    }

    fn edit(
        &self,
        id: ProjectId,
        expected: Revision,
        commands: &[EditCommand],
        origin: Origin,
    ) -> Result<Arc<TimelineDto>> {
        let assets = self.assets(id)?;
        let catalog = catalog(&assets);
        self.with_history(id, |history| {
            if history.revision() != expected {
                return Err(ServiceError::Conflict {
                    current_revision: history.revision().0,
                });
            }
            let commands = self.completed(history.timeline(), commands, &assets, &catalog);
            let step = history
                .apply(&commands, &catalog)
                .map_err(|error| mapping::edit(&error))?;
            if let Some((forward, backward)) = step {
                self.save(
                    id,
                    expected,
                    history,
                    &HistoryChange::Applied {
                        forward: Box::new(forward),
                        backward: Box::new(backward),
                        origin,
                    },
                )?;
            }
            Ok(self.described(id, history))
        })
    }

    fn step(&self, id: ProjectId, advance: fn(&mut History) -> bool) -> Result<Arc<TimelineDto>> {
        self.with_history(id, |history| {
            let expected = history.revision();
            if advance(history) {
                self.save(id, expected, history, &HistoryChange::CursorMoved)?;
            }
            Ok(self.described(id, history))
        })
    }

    fn assets(&self, id: ProjectId) -> Result<Vec<Asset>> {
        self.ports
            .projects
            .assets(id)
            .map_err(mapping::storage("project"))
    }

    fn ai_choices(&self) -> Result<AiChoices> {
        let saved = self
            .ports
            .settings
            .ai_choices()
            .map_err(mapping::storage("settings"))?;
        Ok(saved.unwrap_or_default())
    }

    fn connect(&self, choice: &ModelChoice, purpose: AiPurpose) -> Result<Arc<dyn AiProvider>> {
        let provider = self
            .ports
            .ai
            .connect(choice)
            .map_err(|error| mapping::provider(&error))?;
        Ok(Arc::new(Recorded {
            provider,
            log: Arc::clone(&self.ports.calls),
            purpose,
            connection: choice.connection,
        }))
    }

    fn assistant(&self, task: AiTask) -> Result<Arc<dyn AiProvider>> {
        self.stop_choosing();
        let choices = self.ai_choices()?;
        let choice = match task {
            AiTask::Draft | AiTask::Script => choices.drafts,
            AiTask::Change => choices.changes,
            AiTask::Post => choices.posts.or_else(|| {
                let usual = choices.drafts.or(choices.changes);
                usual.map(|usual| self.ports.ai.lighter(usual))
            }),
        }
        .ok_or(ServiceError::AssistantOff)?;
        let provider = self.connect(&choice, task.into())?;
        let consent = || {
            self.ports
                .settings
                .cloud_consent()
                .map_err(mapping::storage("settings"))
        };
        if provider.is_remote() && !consent()? {
            return Err(ServiceError::ConsentRequired);
        }
        Ok(provider)
    }

    fn drafting(&self, id: ProjectId, brief: Option<&Brief>) -> Result<(Drafting, Revision)> {
        let scope = self.scope(id).filter(|_| brief.is_none());
        let assets = self.assets(id)?;
        let mut sources = Vec::with_capacity(assets.len());
        let mut sounds = Vec::new();
        for asset in &assets {
            let analysis = self
                .ports
                .projects
                .analysis(asset.id)
                .map_err(mapping::storage("asset"))?;
            let facts = asset.facts();
            if analysis.is_none() && self.is_of_brand(asset) {
                continue;
            }
            if !facts.has_video {
                sounds.push((
                    asset.id,
                    OnlySound {
                        name: file_name(asset),
                        duration: facts.duration,
                        analysis,
                        beats: self.known_beats(asset.id)?.unwrap_or_default(),
                    },
                ));
                continue;
            }
            sources.push((
                asset.id,
                Source {
                    name: file_name(asset),
                    duration: facts.duration,
                    has_audio: facts.has_audio,
                    analysis,
                },
            ));
        }
        if sources.iter().all(|(_, source)| source.analysis.is_none()) {
            return Err(mapping::invalid("analyze at least one video first"));
        }
        let kit = self.brand()?;
        let (base, revision) = self.with_history(id, |history| {
            Ok((Arc::clone(history.timeline()), history.revision()))
        })?;
        let library = Library {
            transcripts: self.transcripts(&assets)?,
            assets: assets.clone(),
        };
        let drafting = Drafting::new(&base, scope, Arc::new(catalog(&assets)), sources, brief)
            .and_then(|drafting| drafting.with_brand(kit))
            .map_err(mapping::invalid)?
            .with_library(library)
            .with_presets(self.effect_presets()?)
            .with_sounds(sounds);
        Ok((drafting, revision))
    }

    fn drafting_within(
        &self,
        id: ProjectId,
        limit: Option<&Limit>,
    ) -> Result<(Drafting, Revision)> {
        let (drafting, revision) = self.drafting(id, None)?;
        let drafting = match limit {
            Some(limit) => drafting.limited(limit).map_err(mapping::invalid)?,
            None => drafting,
        };
        Ok((drafting, revision))
    }

    fn draft_message(
        &self,
        drafting: &Drafting,
        brief: &Brief,
        examples: &[Example],
        choice: ExampleChoiceDto,
    ) -> Result<String> {
        let profile = self
            .ports
            .settings
            .profile()
            .map_err(mapping::storage("profile"))?;
        let avoids_titles = self
            .draft_habits(examples, choice)?
            .contains(&Habit::NoTitles);
        let is_chosen = matches!(choice, ExampleChoiceDto::Like(_));
        Ok(assistant::draft_message(
            drafting,
            brief,
            profile.as_ref(),
            avoids_titles,
            &inspiration::section(examples, is_chosen),
        ))
    }

    fn refine_message(&self, drafting: &Drafting, request: &str) -> Result<String> {
        let profile = self
            .ports
            .settings
            .profile()
            .map_err(mapping::storage("profile"))?;
        Ok(assistant::refine_message(
            drafting,
            request,
            profile.as_ref(),
        ))
    }

    async fn generate(
        &self,
        id: ProjectId,
        brief: Brief,
        choice: ExampleChoiceDto,
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let provider = self.assistant(AiTask::Draft)?;
        let started = Instant::now();
        let planned = self.within_brand(id, &brief)?;
        let (mut drafting, base) = self.drafting(id, Some(&planned))?;
        let examples = self.examples_for(id, &brief.text, choice)?;
        let message = self.draft_message(&drafting, &planned, &examples, choice)?;
        let usage = assistant::run(
            provider.as_ref(),
            &mut drafting,
            message,
            &job.cancel,
            |value| job.progress(value),
        )
        .await?;
        let mut extra = self.frame_faces(id, &drafting, &job.cancel).await?;
        let before = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let request = brief.text.to_lowercase();
        let wants_captions = ["subt", "caption"]
            .iter()
            .any(|word| request.contains(word));
        extra.extend(domain::habitual_edits(
            &self.draft_habits(&examples, choice)?,
            &before,
            drafting.timeline(),
            wants_captions,
        ));
        let followed = self.follow_asked(id, &drafting, extra, &job.cancel).await?;
        let mut commands = followed.commands.clone();
        let branded = drafting.brand_choice().unwrap_or(before.is_branded());
        let brand = self.brand_after(id, &drafting, &commands, Some(branded));
        commands.extend(brand);
        let (revision, summary) = self.accept(id, base, drafting, commands)?;
        let summary = followed.told(summary);
        let accepted = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        self.ports
            .settings
            .save_last_draft(id, &accepted)
            .map_err(mapping::storage("settings"))?;
        self.ports
            .projects
            .record_draft(
                id,
                &DraftRecord {
                    brief,
                    model: provider.model().into(),
                    revision: Revision(revision),
                    input_tokens: usage.input_tokens,
                    output_tokens: usage.output_tokens,
                    latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                },
            )
            .map_err(mapping::storage("project"))?;
        Ok(JobOutcome::TimelineEdited { revision, summary })
    }

    async fn refine(
        &self,
        id: ProjectId,
        request: &str,
        limit: Option<&Limit>,
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let provider = self.assistant(AiTask::Change)?;
        let (mut drafting, base) = self.drafting_within(id, limit)?;
        let scope = drafting.scope();
        let message = self.refine_message(&drafting, request)?;
        assistant::run(
            provider.as_ref(),
            &mut drafting,
            message,
            &job.cancel,
            |value| job.progress(value),
        )
        .await?;
        let framing = self.frame_faces(id, &drafting, &job.cancel).await?;
        let framing = EditCommand::inside(scope, framing);
        let followed = self
            .follow_asked(id, &drafting, framing, &job.cancel)
            .await?;
        let mut commands = followed.commands.clone();
        let brand = self.brand_after(id, &drafting, &commands, drafting.brand_choice());
        commands.extend(brand);
        let (revision, summary) = self.accept(id, base, drafting, commands)?;
        let summary = followed.told(summary);
        Ok(JobOutcome::TimelineEdited { revision, summary })
    }

    fn preferences(&self) -> Result<Vec<Preference>> {
        self.ports
            .settings
            .preferences()
            .map_err(mapping::storage("settings"))
    }

    fn active_habits(&self) -> Result<Vec<Habit>> {
        let ratings = self.ratings()?;
        let preferences = self.preferences()?.into_iter();
        Ok(preferences
            .filter(|preference| preference.is_active(&ratings))
            .map(|preference| preference.habit)
            .collect())
    }

    fn change_preferences(&self, change: impl FnOnce(&mut Vec<Preference>)) -> Result<()> {
        let mut preferences = self.preferences()?;
        change(&mut preferences);
        self.ports
            .settings
            .save_preferences(&preferences)
            .map_err(mapping::storage("settings"))
    }

    fn learn(&self, id: ProjectId, exported: &Timeline) -> Result<()> {
        let draft = self
            .ports
            .settings
            .last_draft(id)
            .map_err(mapping::storage("settings"))?;
        let Some(draft) = draft else {
            return Ok(());
        };
        let habits = domain::corrections(&draft.unnested(), &exported.unnested());
        if habits.is_empty() {
            return Ok(());
        }
        self.change_preferences(|known| domain::learn(known, id, habits))
    }

    async fn frame_faces(
        &self,
        id: ProjectId,
        drafting: &Drafting,
        cancel: &CancelFlag,
    ) -> Result<Vec<EditCommand>> {
        let scope = drafting.scope();
        let known = drafting.protected_base().map(|base| {
            let opened = scope.and_then(|sequence| base.opened(sequence));
            Arc::new(opened.unwrap_or_else(|| base.clone()))
        });
        let before = match known {
            Some(known) => known,
            None => self.with_history(id, |history| Ok(view(history, scope)))?,
        };
        let after = drafting.timeline().clone();
        let (assets, finder) = (self.assets(id)?, Arc::clone(&self.ports.faces));
        let cancel = cancel.clone();
        blocking(move || {
            manual::frame_new_clips(&before, &after, &assets, finder.as_ref(), &cancel)
        })
        .await
    }

    fn accept(
        &self,
        id: ProjectId,
        base: Revision,
        drafting: Drafting,
        framing: Vec<EditCommand>,
    ) -> Result<(u64, String)> {
        drafting.respects_limits().map_err(mapping::invalid)?;
        let is_limited = drafting.protected_base().is_some();
        if is_limited {
            drafting
                .respects_limits_after(&framing, &catalog(&self.assets(id)?))
                .map_err(mapping::invalid)?;
        }
        let summary = drafting.summary().unwrap_or_default().to_owned();
        let mut commands = drafting.into_commands();
        commands.extend(framing);
        let edited = match self.edit(id, base, &commands, Origin::Assistant) {
            Err(ServiceError::Conflict { current_revision }) if !is_limited => {
                let current = Revision(current_revision);
                self.edit(id, current, &commands, Origin::Assistant)
                    .map_err(|_| ServiceError::Conflict { current_revision })?
            }
            result => result?,
        };
        Ok((edited.revision, summary))
    }

    fn read_asset(&self, path: &str) -> Result<Asset> {
        let path = std::path::absolute(path).map_err(|error| mapping::internal(&error))?;
        let content_hash = fingerprint(&path)
            .map_err(|error| mapping::invalid(format!("{}: {error}", path.display())))?;
        let info = self.ports.probe.probe(&path).map_err(mapping::media)?;
        let known = self
            .ports
            .projects
            .asset_path(&content_hash)
            .map_err(mapping::storage("asset"))?;
        let path = known
            .filter(|known| fingerprint(known).is_ok_and(|hash| hash == content_hash))
            .unwrap_or(path);
        Ok(Asset {
            id: AssetId::generate(),
            path,
            content_hash,
            info,
        })
    }

    fn import(&self, id: ProjectId, paths: &[String], job: &JobHandle) -> Result<JobOutcome> {
        let mut found = Vec::with_capacity(paths.len());
        for (path, done) in paths.iter().zip(0_u16..) {
            if job.cancel.is_cancelled() {
                return Err(ServiceError::Cancelled);
            }
            found.push(self.read_asset(path)?);
            let total = f32::from(u16::try_from(paths.len()).unwrap_or(u16::MAX));
            job.progress(f32::from(done + 1) / total);
        }
        let assets = found
            .iter()
            .map(|asset| {
                self.ports
                    .projects
                    .add_asset(id, asset)
                    .map(|id| *id.as_uuid())
                    .map_err(mapping::storage("project"))
            })
            .collect::<Result<_>>()?;
        Ok(JobOutcome::AssetsImported { assets })
    }

    fn light_copy(&self, asset: &Asset) -> PathBuf {
        let name = format!("{}.mp4", asset.content_hash);
        self.ports.light_copies.join(name)
    }

    fn light_copies(&self, assets: &[Asset]) -> LightCopies {
        assets
            .iter()
            .map(|asset| (asset.id, self.light_copy(asset)))
            .filter(|(_, path)| path.is_file())
            .collect()
    }

    fn prepare_preview(&self, id: ProjectId, asset: &Asset, job: &JobHandle) -> Result<JobOutcome> {
        std::fs::create_dir_all(&self.ports.light_copies)
            .map_err(|error| mapping::internal(&error))?;
        let mut silent = asset.clone();
        silent.info.has_audio = false;
        let request = ExportRequest {
            timeline: Arc::new(manual::source_timeline(&silent, manual::LIGHT_VIEW)?),
            assets: HashMap::from([(asset.id, silent)]),
            output: self.light_copy(asset),
            loudness: None,
            encoding: Encoding::default(),
        };
        self.ports
            .exporter
            .export(&request, &job.cancel, &|value| job.progress(value))
            .map_err(mapping::media)?;
        if self.is_shown(id) {
            self.with_history(id, |history| self.show(id, history))?;
        }
        self.keep_light_copies_in_limit();
        Ok(JobOutcome::PreviewPrepared {
            asset: *asset.id.as_uuid(),
        })
    }

    fn analyze(&self, asset: &Asset, job: &JobHandle) -> Result<JobOutcome> {
        let analysis = self
            .ports
            .analyzer
            .analyze(asset, &job.cancel, &|value| job.progress(value))
            .map_err(mapping::media)?;
        self.ports
            .projects
            .save_analysis(asset.id, &analysis)
            .map_err(mapping::storage("asset"))?;
        let asset = *asset.id.as_uuid();
        self.events
            .publish(IntegrationEvent::AssetAnalyzed { asset_id: asset });
        Ok(JobOutcome::AssetAnalyzed { asset })
    }

    fn export_requests(&self, id: ProjectId, options: &ExportDto) -> Result<Vec<ExportRequest>> {
        let output =
            std::path::absolute(&options.output).map_err(|error| mapping::internal(&error))?;
        let assets = self.assets(id)?;
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        if timeline.clips().next().is_none() {
            return Err(invalid("the timeline is empty"));
        }
        let preset = options.platform.map(PlatformDto::preset);
        let target = preset.map_or(SOCIAL_LOUDNESS, |preset| preset.loudness_lufs);
        let loudness = options.social_loudness.then_some(target);
        let encoding = preset.map_or_else(Encoding::default, mapping::posts::encoding);
        let usual = preset.filter(|_| options.formats.is_empty());
        let formats = usual.map_or_else(|| options.formats.clone(), |preset| vec![preset.format]);
        let known = catalog(&assets);
        let request = |timeline, output| ExportRequest {
            timeline,
            assets: assets
                .iter()
                .map(|asset| (asset.id, asset.clone()))
                .collect(),
            output,
            loudness,
            encoding,
        };
        let mut requests = Vec::new();
        for format in &formats {
            let mut commands = manual::change_format(&timeline, &assets, *format);
            commands.extend(preset.and_then(|preset| at_rate(&timeline, *format, preset)));
            let changed = domain::apply(&timeline, &commands, &known)
                .map_err(|error| mapping::edit(&error))?;
            let file = if formats.len() > 1 {
                named(&output, format.file_suffix())
            } else if preset.is_some() {
                unused(&output)
            } else {
                output.clone()
            };
            requests.push(request(Arc::new(changed), file));
        }
        if requests.is_empty() {
            requests.push(request(timeline, output));
        }
        let replaces = |request: &ExportRequest| {
            assets
                .iter()
                .any(|asset| same_file(&asset.path, &request.output))
        };
        if requests.iter().any(replaces) {
            return Err(invalid("the output would replace a source file"));
        }
        Ok(requests)
    }
}

fn file_name(asset: &Asset) -> String {
    let name = asset.path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn view(history: &History, scope: Option<SequenceId>) -> Arc<Timeline> {
    let opened = scope.and_then(|sequence| history.timeline().opened(sequence));
    opened.map_or_else(|| Arc::clone(history.timeline()), Arc::new)
}

fn speaks(request: &TimelineCommandDto) -> bool {
    match request {
        TimelineCommandDto::PlaceAsset { .. }
        | TimelineCommandDto::CreateCaptions
        | TimelineCommandDto::Montage {
            edit: contracts::MontageDto::Replace { .. },
        } => true,
        TimelineCommandDto::InNested { commands, .. } => commands.iter().any(speaks),
        _ => false,
    }
}

fn at_rate(timeline: &Timeline, format: FormatDto, preset: &Preset) -> Option<EditCommand> {
    let (width, height) = format.size();
    let canvas = Canvas {
        frame_rate: FrameRate::new(preset.frames_per_second, 1).ok()?,
        ..timeline.canvas().with_size(width, height)
    };
    Some(EditCommand::SetCanvas { canvas })
}

fn named(output: &Path, suffix: &str) -> PathBuf {
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    unused(&output.with_file_name(format!("{stem}-{suffix}.mp4")))
}

fn unused(output: &Path) -> PathBuf {
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    let mut free = output.to_owned();
    let mut copy = 2;
    while free.exists() {
        free = output.with_file_name(format!("{stem} ({copy}).mp4"));
        copy += 1;
    }
    free
}

pub(crate) fn catalog(assets: &[Asset]) -> AssetCatalog {
    assets
        .iter()
        .map(|asset| (asset.id, asset.facts()))
        .collect()
}

fn same_file(source: &Path, output: &Path) -> bool {
    let resolve = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    resolve(source) == resolve(output)
}

fn fingerprint(path: &PathBuf) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    let mut hasher = Sha256::new();
    hasher.update(length.to_le_bytes());
    let last = length.saturating_sub(FINGERPRINT_BLOCK);
    for offset in [0, last / 2, last] {
        file.seek(SeekFrom::Start(offset))?;
        let mut block = Vec::new();
        file.by_ref()
            .take(FINGERPRINT_BLOCK)
            .read_to_end(&mut block)?;
        hasher.update(&block);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(mapping::internal(&error)))
}

#[async_trait]
impl ProjectService for Core {
    async fn create(&self, name: String) -> Result<ProjectSummary> {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(mapping::invalid("the project needs a name"));
        }
        let project = Project {
            id: ProjectId::generate(),
            name,
        };
        let style = self.shared.brand()?.templates.into_iter().next();
        let timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL)
            .map_err(|error| mapping::internal(&error))?
            .with_text_style(style.map_or_default(|template| template.style));
        self.shared
            .ports
            .projects
            .create(&project, &timeline)
            .map_err(mapping::storage("project"))?;
        self.shared.start_tools(project.id)?;
        let (shared, id) = (Arc::clone(&self.shared), project.id);
        blocking(move || {
            shared.start_branded(id);
            Ok(())
        })
        .await?;
        Ok(summary(project))
    }

    async fn list(&self) -> Result<Vec<ProjectSummary>> {
        let projects = self
            .shared
            .ports
            .projects
            .list()
            .map_err(mapping::storage("project"))?;
        Ok(projects.into_iter().map(summary).collect())
    }
}

fn summary(project: Project) -> ProjectSummary {
    ProjectSummary {
        id: *project.id.as_uuid(),
        name: project.name,
    }
}

#[async_trait]
impl MediaLibraryService for Core {
    async fn import(&self, project: Uuid, paths: Vec<String>) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        self.shared.assets(id)?;
        if paths.is_empty() {
            return Err(mapping::invalid("choose at least one file"));
        }
        let shared = Arc::clone(&self.shared);
        Ok(self.jobs.spawn(JobKind::Import, Lane::Network, move |job| {
            blocking(move || shared.import(id, &paths, &job))
        }))
    }

    async fn assets(&self, project: Uuid) -> Result<Vec<AssetDto>> {
        self.shared
            .assets(ProjectId::from_uuid(project))?
            .iter()
            .map(|asset| {
                let analysis = self
                    .shared
                    .ports
                    .projects
                    .analysis(asset.id)
                    .map_err(mapping::storage("asset"))?;
                let credit = self.shared.credit(asset)?;
                Ok(mapping::asset(asset, analysis.is_some(), credit.as_ref()))
            })
            .collect()
    }

    async fn thumbnail(&self, project: Uuid, asset: Uuid, at_ticks: i64) -> Result<ThumbnailDto> {
        let asset = self.shared.asset(project, asset)?;
        let shared = Arc::clone(&self.shared);
        let waiting = WaitingThumbnail::new(&self.shared);
        let _permit = self.shared.thumbnails.acquire().await;
        blocking(move || {
            let _waiting = waiting;
            let image = shared
                .ports
                .preview
                .thumbnail(&asset, TimeCode::from_ticks(at_ticks))
                .map_err(mapping::media)?;
            Ok(ThumbnailDto {
                width: image.width,
                height: image.height,
                rgba: image.rgba,
            })
        })
        .await
    }

    async fn prepare_preview(&self, project: Uuid, asset: Uuid) -> Result<Option<JobId>> {
        let found = self.shared.asset(project, asset)?;
        let info = &found.info;
        let is_heavy = info.kind == MediaKind::Video
            && info.width.max(info.height) > manual::FULL_VIEW
            && found.path.is_file();
        if self.shared.ports.player.is_none()
            || !is_heavy
            || self.shared.light_copy(&found).is_file()
        {
            return Ok(None);
        }
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        let work = move |job| blocking(move || shared.prepare_preview(id, &found, &job));
        Ok(Some(self.jobs.spawn(JobKind::Preview, Lane::Preview, work)))
    }

    async fn waveform(&self, project: Uuid, asset: Uuid) -> Result<Vec<u8>> {
        let asset = self.shared.asset(project, asset)?;
        let shared = Arc::clone(&self.shared);
        let _permit = self.shared.waveforms.acquire().await;
        blocking(move || {
            shared
                .ports
                .preview
                .waveform(&asset, &CancelFlag::default())
                .map_err(mapping::media)
        })
        .await
    }
}

impl PlaybackService for Core {
    fn open(&self, project: Uuid) -> Result<()> {
        let id = ProjectId::from_uuid(project);
        self.shared.mark_light_copies_used(id)?;
        self.shared.with_history(id, |history| {
            *self.shared.shown() = Shown {
                project: Some(id),
                ..Shown::default()
            };
            self.shared.show(id, history)?;
            self.shared.start_after_intro(history.timeline());
            Ok(())
        })
    }

    fn open_nested(&self, project: Uuid, sequence: Uuid) -> Result<()> {
        let id = ProjectId::from_uuid(project);
        let sequence = SequenceId::from_uuid(sequence);
        self.shared.with_history(id, |history| {
            if history.timeline().sequence(sequence).is_none() {
                return Err(mapping::edit(&EditError::UnknownSequence(sequence)));
            }
            *self.shared.shown() = Shown {
                project: Some(id),
                sequence: Some(sequence),
                is_source: false,
            };
            self.shared.show(id, history)
        })
    }

    fn open_source(&self, project: Uuid, asset: Uuid) -> Result<()> {
        let asset = self.shared.asset(project, asset)?;
        let timeline = manual::source_timeline(&asset, manual::FULL_VIEW)?;
        self.shared.shown().is_source = true;
        if let Some(player) = &self.shared.ports.player {
            let light = self.shared.light_copies(std::slice::from_ref(&asset));
            player.show(
                Arc::new(timeline),
                HashMap::from([(asset.id, asset)]),
                light,
            );
        }
        Ok(())
    }

    fn play(&self) {
        if let Some(player) = &self.shared.ports.player {
            player.play();
        }
    }

    fn pause(&self) {
        if let Some(player) = &self.shared.ports.player {
            player.pause();
        }
    }

    fn seek(&self, ticks: i64) {
        if let Some(player) = &self.shared.ports.player {
            player.seek(TimeCode::from_ticks(ticks));
        }
    }

    fn state(&self) -> PlaybackStateDto {
        let state = self
            .shared
            .ports
            .player
            .as_ref()
            .map_or_else(PlaybackState::default, |player| player.state());
        PlaybackStateDto {
            playing: state.playing,
            position_ticks: state.position.ticks(),
        }
    }
}

#[async_trait]
impl AnalysisService for Core {
    async fn analyze(&self, project: Uuid, asset: Uuid) -> Result<JobId> {
        let asset = self.shared.asset(project, asset)?;
        let shared = Arc::clone(&self.shared);
        Ok(self.jobs.spawn(JobKind::Analysis, Lane::Heavy, move |job| {
            blocking(move || shared.analyze(&asset, &job))
        }))
    }

    async fn analysis(&self, asset: Uuid) -> Result<AnalysisDto> {
        let analysis = self
            .shared
            .ports
            .projects
            .analysis(AssetId::from_uuid(asset))
            .map_err(mapping::storage("asset"))?
            .ok_or_else(|| ServiceError::NotFound {
                entity: "analysis".into(),
            })?;
        Ok(AnalysisDto {
            language: analysis.transcript.language,
            segments: analysis
                .transcript
                .segments
                .into_iter()
                .map(|segment| SegmentDto {
                    start_ticks: segment.range.start().ticks(),
                    end_ticks: segment.range.end().ticks(),
                    text: segment.text,
                })
                .collect(),
            silences: analysis.silences.len(),
            scene_cuts: analysis.scene_cuts.len(),
        })
    }
}

#[async_trait]
impl AiEditService for Core {
    async fn generate_draft(&self, project: Uuid, brief: BriefDto) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        let choice = brief.example;
        let brief = mapping::brief(brief)?;
        self.shared.assets(id)?;
        self.shared.suit_tools(id, &brief.text)?;
        self.shared.assistant(AiTask::Draft)?;
        self.shared.drafting(id, Some(&brief))?;
        self.shared.examples_for(id, &brief.text, choice)?;
        let shared = Arc::clone(&self.shared);
        Ok(self
            .jobs
            .spawn(JobKind::Draft, Lane::Network, move |job| async move {
                rhythm::measure_music(&shared, id).await?;
                shared.generate(id, brief, choice, &job).await
            }))
    }

    async fn refine(&self, project: Uuid, request: String) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        if request.trim().is_empty() {
            return Err(mapping::invalid("the request is empty"));
        }
        self.shared.assistant(AiTask::Change)?;
        self.shared.drafting(id, None)?;
        let shared = Arc::clone(&self.shared);
        Ok(self
            .jobs
            .spawn(JobKind::Refinement, Lane::Network, move |job| async move {
                rhythm::measure_music(&shared, id).await?;
                shared.refine(id, &request, None, &job).await
            }))
    }

    async fn write_script(&self, project: Uuid, brief: BriefDto) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        let brief = mapping::brief(brief)?;
        self.shared.assistant(AiTask::Script)?;
        self.shared.script_message(id, &brief)?;
        let shared = Arc::clone(&self.shared);
        Ok(self
            .jobs
            .spawn(JobKind::Script, Lane::Network, move |job| async move {
                shared.write_script(id, &brief, &job).await
            }))
    }

    async fn preview_outbound(&self, project: Uuid, request: AiRequestDto) -> Result<String> {
        let id = ProjectId::from_uuid(project);
        rhythm::measure_music(&self.shared, id).await?;
        match request {
            AiRequestDto::Draft { brief } => {
                let choice = brief.example;
                let brief = mapping::brief(brief)?;
                let brief = self.shared.within_brand(id, &brief)?;
                let (drafting, _) = self.shared.drafting(id, Some(&brief))?;
                let examples = self.shared.examples_for(id, &brief.text, choice)?;
                self.shared
                    .draft_message(&drafting, &brief, &examples, choice)
            }
            AiRequestDto::Change { request } => {
                let (drafting, _) = self.shared.drafting(id, None)?;
                self.shared.refine_message(&drafting, &request)
            }
            AiRequestDto::ChangeWithin { request, limit } => {
                let limit = montage::limit(limit);
                let (drafting, _) = self.shared.drafting_within(id, Some(&limit))?;
                self.shared.refine_message(&drafting, &request)
            }
            AiRequestDto::Script { brief } => {
                self.shared.script_message(id, &mapping::brief(brief)?)
            }
            AiRequestDto::Post { platform, language } => {
                let (message, _) = self.shared.post_message(id, platform, language)?;
                Ok(message)
            }
        }
    }
}

#[async_trait]
impl TimelineService for Core {
    async fn snapshot(&self, project: Uuid) -> Result<Arc<TimelineDto>> {
        let id = ProjectId::from_uuid(project);
        self.shared
            .with_history(id, |history| Ok(self.shared.described(id, history)))
    }

    async fn apply(
        &self,
        project: Uuid,
        expected_revision: u64,
        commands: Vec<TimelineCommandDto>,
    ) -> Result<Arc<TimelineDto>> {
        let id = ProjectId::from_uuid(project);
        let current = self
            .shared
            .with_history(id, |history| Ok(history.revision()))?;
        if current != Revision(expected_revision) {
            return Err(ServiceError::Conflict {
                current_revision: current.0,
            });
        }
        check_luts(&commands)?;
        let commands = self.shared.plan(id, commands)?;
        self.shared.edit(id, current, &commands, Origin::User)
    }

    async fn follow_face(&self, project: Uuid, clip: Uuid) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.follow_face(ProjectId::from_uuid(project), clip)).await
    }

    async fn create_multicam(&self, project: Uuid, recordings: Vec<Uuid>) -> Result<JobId> {
        let recordings = recordings
            .into_iter()
            .map(|asset| self.shared.asset(project, asset))
            .collect::<Result<Vec<_>>>()?;
        multicam::check(&recordings)?;
        let (shared, id) = (Arc::clone(&self.shared), ProjectId::from_uuid(project));
        let work = move |job| blocking(move || shared.create_multicam(id, &recordings, &job));
        Ok(self.jobs.spawn(JobKind::Multicam, Lane::Network, work))
    }

    async fn mask_face(&self, project: Uuid, clip: Uuid) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.mask_face(ProjectId::from_uuid(project), clip)).await
    }

    async fn copy(&self, project: Uuid, clips: Vec<Uuid>) -> Result<String> {
        let id = ProjectId::from_uuid(project);
        self.shared.with_history(id, |history| {
            let first = clips.first().copied().map(ClipId::from_uuid);
            let scope = first.and_then(|clip| history.timeline().sequence_with(clip));
            manual::copy(&view(history, scope), &clips)
        })
    }

    async fn undo(&self, project: Uuid) -> Result<Arc<TimelineDto>> {
        self.shared
            .step(ProjectId::from_uuid(project), History::undo)
    }

    async fn redo(&self, project: Uuid) -> Result<Arc<TimelineDto>> {
        self.shared
            .step(ProjectId::from_uuid(project), History::redo)
    }
}

fn check_luts(commands: &[TimelineCommandDto]) -> Result<()> {
    for command in commands {
        if let TimelineCommandDto::InNested { commands, .. } = command {
            check_luts(commands)?;
        }
        let TimelineCommandDto::SetLut { lut: Some(lut), .. } = command else {
            continue;
        };
        let content = std::fs::read_to_string(&lut.path).unwrap_or_default();
        if Cube::parse(&content).is_none() {
            return Err(ServiceError::Invalid {
                reason: "the color file is not a valid .cube".into(),
            });
        }
    }
    Ok(())
}

#[async_trait]
impl ExportService for Core {
    async fn export(&self, project: Uuid, options: ExportDto) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        let requests = self.shared.export_requests(id, &options)?;
        let shared = Arc::clone(&self.shared);
        Ok(self.jobs.spawn(JobKind::Export, Lane::Heavy, move |job| {
            blocking(move || {
                let total = f32::from(u8::try_from(requests.len()).unwrap_or(u8::MAX));
                let mut paths = Vec::new();
                for (request, done) in requests.iter().zip(0_u8..) {
                    let report = |value| job.progress((f32::from(done) + value) / total);
                    let beside = shared.deliver(request, options.subtitles, &job, &report)?;
                    paths.push(request.output.display().to_string());
                    paths.extend(beside.map(|path| path.display().to_string()));
                }
                if let Some(request) = requests.first()
                    && let Err(error) = shared.learn(id, &request.timeline)
                {
                    tracing::warn!(%error, "the corrections were not remembered");
                }
                if let Some(request) = requests.first()
                    && let Err(error) = shared
                        .without_brand(id, &request.timeline)
                        .and_then(|plain| shared.remember_style(id, &plain))
                {
                    tracing::warn!(%error, "the style was not remembered");
                }
                Ok(JobOutcome::Exported { paths })
            })
        }))
    }
}

#[async_trait]
impl JobService for Core {
    async fn status(&self, job: JobId) -> Result<JobStatusDto> {
        self.jobs.status(job)
    }

    async fn cancel(&self, job: JobId) -> Result<()> {
        self.jobs.cancel(job)
    }

    async fn watch(&self, job: JobId) -> Result<BoxStream<JobStatusDto>> {
        self.jobs.watch(job)
    }
}

#[async_trait]
impl SettingsService for Core {
    async fn profile(&self) -> Result<Option<EditorialProfileDto>> {
        let profile = self
            .shared
            .ports
            .settings
            .profile()
            .map_err(mapping::storage("profile"))?;
        Ok(profile.map(mapping::profile_to))
    }

    async fn save_profile(&self, profile: EditorialProfileDto) -> Result<()> {
        self.shared
            .ports
            .settings
            .save_profile(&mapping::profile_from(profile))
            .map_err(mapping::storage("profile"))
    }

    async fn cloud_consent(&self) -> Result<bool> {
        self.shared
            .ports
            .settings
            .cloud_consent()
            .map_err(mapping::storage("settings"))
    }

    async fn set_cloud_consent(&self, granted: bool) -> Result<()> {
        self.shared
            .ports
            .settings
            .set_cloud_consent(granted)
            .map_err(mapping::storage("settings"))
    }

    async fn ai_settings(&self) -> Result<AiSettingsDto> {
        self.shared.ai_choices().map(mapping::ai_settings)
    }

    async fn save_ai_settings(&self, settings: AiSettingsDto) -> Result<()> {
        let choices = mapping::ai_choices(&settings)?;
        self.shared
            .ports
            .settings
            .save_ai_choices(&choices)
            .map_err(mapping::storage("settings"))
    }

    async fn ai_models(&self, connection: AiConnectionDto) -> Result<Vec<String>> {
        self.shared
            .ports
            .ai
            .models(mapping::connection_from(connection))
            .await
            .map_err(|error| mapping::provider(&error))
    }

    async fn save_brand(&self, style: TextStyleDto) -> Result<()> {
        let kit = self.shared.brand()?;
        let kit = kit.with_style(mapping::text_style_from(style));
        self.save_brand_kit(mapping::brand::kit(&kit)).await
    }

    async fn preferences(&self) -> Result<Vec<PreferenceDto>> {
        let (known, ratings) = (self.shared.preferences()?, self.shared.ratings()?);
        let known = known.iter();
        Ok(known
            .map(|preference| mapping::preference(preference, &ratings))
            .collect())
    }

    async fn use_preference(&self, habit: HabitDto) -> Result<()> {
        self.shared.change_preferences(|known| {
            for preference in known {
                if mapping::habit(&preference.habit) == habit {
                    preference.chosen = true;
                }
            }
        })
    }

    async fn forget_preference(&self, habit: HabitDto) -> Result<()> {
        self.shared
            .change_preferences(|known| known.retain(|own| mapping::habit(&own.habit) != habit))
    }

    async fn test_ai(&self, model: AiModelDto) -> Result<u64> {
        let choice = mapping::model_from(&model)?;
        let provider = self.shared.connect(&choice, AiPurpose::Test)?;
        let started = Instant::now();
        assistant::check(provider.as_ref()).await?;
        Ok(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))
    }
}

#[async_trait]
impl DictationService for Core {
    async fn start_dictation(&self) -> Result<()> {
        let dictation = Arc::clone(&self.shared.ports.dictation);
        blocking(move || dictation.start().map_err(mapping::media)).await
    }

    async fn finish_dictation(&self) -> Result<String> {
        let dictation = Arc::clone(&self.shared.ports.dictation);
        blocking(move || dictation.finish().map_err(mapping::media)).await
    }

    async fn cancel_dictation(&self) {
        let dictation = Arc::clone(&self.shared.ports.dictation);
        let stopped = blocking(move || {
            dictation.cancel();
            Ok(())
        });
        if let Err(error) = stopped.await {
            tracing::warn!(%error, "the dictation was not cancelled");
        }
    }
}

impl EventStream for Core {
    fn subscribe(&self) -> BoxStream<EventEnvelope> {
        let shared = Arc::clone(&self.shared);
        Box::pin(
            BroadcastStream::new(self.shared.events.sender.subscribe()).map(move |event| {
                event.unwrap_or_else(|_| shared.events.envelope(IntegrationEvent::Resync))
            }),
        )
    }
}
