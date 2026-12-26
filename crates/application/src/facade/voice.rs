use super::{AiTask, Core, Shared, blocking, view};
use crate::jobs::{JobHandle, Lane};
use crate::mapping::{self, invalid};
use crate::{narration, script};
use async_trait::async_trait;
use contracts::{JobId, JobKind, JobOutcome, Result, ServiceError, VoiceScriptDto, VoiceService};
use domain::{Asset, Brief, Content, EditCommand, Origin, ProjectId, TimeCode};
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

impl Shared {
    pub(super) fn script_message(&self, id: ProjectId, brief: &Brief) -> Result<String> {
        let assets = self.assets(id)?;
        let timeline = self.with_history(id, |history| Ok(history.timeline().unnested()))?;
        let voices: HashSet<_> = narration::voice_clips(&timeline)
            .filter_map(|clip| match &clip.content {
                Content::Asset { asset_id, .. } => Some(*asset_id),
                _ => None,
            })
            .collect();
        let transcripts = self.transcripts(&assets)?;
        let names: Vec<_> = assets
            .iter()
            .filter(|asset| !voices.contains(&asset.id))
            .map(|asset| (asset.id, file_name(asset)))
            .collect();
        let sources = names
            .iter()
            .filter_map(|(id, name)| Some((name.as_str(), transcripts.get(id)?)));
        let profile = self
            .ports
            .settings
            .profile()
            .map_err(mapping::storage("profile"))?;
        Ok(script::message(
            brief,
            profile.as_ref(),
            &script::material(sources),
        ))
    }

    pub(super) async fn write_script(
        &self,
        id: ProjectId,
        brief: &Brief,
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let provider = self.assistant(AiTask::Script)?;
        let message = self.script_message(id, brief)?;
        let voice = script::write(provider.as_ref(), brief, message, &job.cancel, |value| {
            job.progress(value);
        })
        .await?;
        self.save_voice_script(id, voice.clone())?;
        Ok(JobOutcome::ScriptWritten { voice })
    }

    fn save_voice_script(&self, id: ProjectId, voice: VoiceScriptDto) -> Result<()> {
        self.ports
            .settings
            .save_voice_script(id, &mapping::voice_script_from(voice))
            .map_err(mapping::storage("settings"))
    }

    fn attach_voice(
        &self,
        id: ProjectId,
        path: &str,
        at: TimeCode,
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let mut asset = self.read_asset(path)?;
        let duration = asset
            .info
            .duration
            .filter(|_| asset.info.has_audio)
            .ok_or_else(|| invalid("the file has no sound"))?;
        asset.id = self
            .ports
            .projects
            .add_asset(id, &asset)
            .map_err(mapping::storage("project"))?;
        let unheard = self.listen_to(&asset, job)?;
        let assets = self.assets(id)?;
        let transcripts = self.transcripts(&assets)?;
        let scope = self.scope(id);
        let (timeline, revision) =
            self.with_history(id, |history| Ok((view(history, scope), history.revision())))?;
        let voice = (asset.id, duration);
        let attached =
            narration::attach(&timeline, voice, at, &transcripts, &super::catalog(&assets))
                .map_err(|error| mapping::edit(&error))?;
        let commands = EditCommand::inside(scope, attached.commands);
        let edited = self.edit(id, revision, &commands, Origin::User)?;
        let without_captions = (!attached.has_captions)
            .then(|| unheard.unwrap_or_else(|| invalid("nothing is said in the file")));
        Ok(JobOutcome::VoiceAttached {
            revision: edited.revision,
            without_captions,
        })
    }

    fn listen_to(&self, asset: &Asset, job: &JobHandle) -> Result<Option<ServiceError>> {
        let known = self
            .ports
            .projects
            .analysis(asset.id)
            .map_err(mapping::storage("asset"))?;
        if known.is_some() {
            return Ok(None);
        }
        match self.analyze(asset, job) {
            Ok(_) => Ok(None),
            Err(ServiceError::Cancelled) => Err(ServiceError::Cancelled),
            Err(error) => {
                tracing::warn!(%error, "the voice was not transcribed");
                Ok(Some(error))
            }
        }
    }
}

fn file_name(asset: &Asset) -> String {
    let name = asset.path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

#[async_trait]
impl VoiceService for Core {
    async fn voice_script(&self, project: Uuid) -> Result<VoiceScriptDto> {
        let stored = self
            .shared
            .ports
            .settings
            .voice_script(ProjectId::from_uuid(project))
            .map_err(mapping::storage("settings"))?;
        Ok(stored.map_or_default(mapping::voice_script))
    }

    async fn save_voice_script(&self, project: Uuid, script: VoiceScriptDto) -> Result<()> {
        self.shared
            .save_voice_script(ProjectId::from_uuid(project), script)
    }

    async fn attach_voice(&self, project: Uuid, path: String, at_ticks: i64) -> Result<JobId> {
        let id = ProjectId::from_uuid(project);
        self.shared.assets(id)?;
        let shared = Arc::clone(&self.shared);
        let at = TimeCode::from_ticks(at_ticks);
        Ok(self.jobs.spawn(JobKind::Voice, Lane::Heavy, move |job| {
            blocking(move || shared.attach_voice(id, &path, at, &job))
        }))
    }
}
