use super::{Core, Shared, blocking};
use crate::jobs::{JobHandle, Lane};
use crate::mapping::{self, examples as example_mapping, invalid};
use async_trait::async_trait;
use contracts::{
    ExampleChoiceDto, ExampleDto, ExampleService, JobId, JobKind, JobOutcome, Result, ServiceError,
};
use domain::{
    Analyses, Asset, CancelFlag, EditorialProfile, Example, ExampleId, Fingerprint, Habit,
    MediaError, MediaKind, ProjectId, Timeline, Transcript,
};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

const MOST_SIMILAR: usize = 3;
const ID_DIGITS: usize = 32;

fn id_of(asset: &Asset) -> Result<ExampleId> {
    let digits = asset.content_hash.get(..ID_DIGITS).unwrap_or_default();
    let id = Uuid::try_parse(digits).map_err(|error| mapping::internal(&error))?;
    Ok(ExampleId::from_uuid(id))
}

fn spoken(speech: &Transcript) -> String {
    let segments = speech.segments.iter();
    let texts: Vec<_> = segments.map(|segment| segment.text.trim()).collect();
    texts.join(" ")
}

impl Shared {
    fn stored_examples(&self) -> Result<Vec<Example>> {
        self.ports
            .examples
            .examples()
            .map_err(mapping::storage("example"))
    }

    fn save_example(&self, example: &Example) -> Result<()> {
        self.ports
            .examples
            .save_example(example)
            .map_err(mapping::storage("example"))
    }

    fn current_profile(&self) -> Result<EditorialProfile> {
        let profile = self.ports.settings.profile();
        Ok(profile
            .map_err(mapping::storage("profile"))?
            .unwrap_or_default())
    }

    pub(super) fn examples_for(
        &self,
        id: ProjectId,
        request: &str,
        choice: ExampleChoiceDto,
    ) -> Result<Vec<Example>> {
        if choice == ExampleChoiceDto::None {
            return Ok(Vec::new());
        }
        let mut known = self.stored_examples()?;
        if let ExampleChoiceDto::Like(chosen) = choice {
            known.retain(|example| *example.id.as_uuid() == chosen);
            if known.is_empty() {
                return Err(ServiceError::NotFound {
                    entity: "example".into(),
                });
            }
            return Ok(known);
        }
        known.retain(|example| example.project != Some(id));
        let profile = self.current_profile()?;
        let found = domain::closest(&known, request, &profile, MOST_SIMILAR);
        Ok(found.into_iter().cloned().collect())
    }

    pub(super) fn draft_habits(
        &self,
        examples: &[Example],
        choice: ExampleChoiceDto,
    ) -> Result<Vec<Habit>> {
        let habits = self.active_habits()?;
        Ok(match (choice, examples) {
            (ExampleChoiceDto::Like(_), [chosen]) => {
                domain::resembling(habits, &chosen.fingerprint)
            }
            _ => habits,
        })
    }

    pub(super) fn remember_style(&self, id: ProjectId, exported: &Timeline) -> Result<()> {
        let exported = exported.unnested();
        let storage = || mapping::storage("project");
        let mut analyses = Analyses::new();
        let music: HashSet<_> = domain::music(&exported).map(|(_, asset)| asset).collect();
        for asset in self.assets(id)? {
            if music.contains(&asset.id)
                && let Err(error) = self.measured_beats(&asset, &CancelFlag::default())
            {
                tracing::warn!(%error, "the tempo of a song was not measured");
            }
            let found = self.ports.projects.analysis(asset.id).map_err(storage())?;
            analyses.extend(found.map(|found| (asset.id, found)));
        }
        let projects = self.ports.projects.list().map_err(storage())?;
        let brief = self.ports.projects.last_brief(id).map_err(storage())?;
        self.save_example(&Example {
            id: ExampleId::from_uuid(*id.as_uuid()),
            name: projects
                .into_iter()
                .find(|project| project.id == id)
                .map_or_else(String::new, |project| project.name),
            project: Some(id),
            brief: brief.map_or_else(String::new, |brief| brief.text),
            profile: self.current_profile()?,
            spoken: domain::spoken(&exported, &analyses),
            fingerprint: Fingerprint::of_timeline(&exported, &analyses),
        })
    }

    fn add_example(&self, path: &str, job: &JobHandle) -> Result<JobOutcome> {
        let mut asset = self.read_asset(path)?;
        let heard = asset.clone();
        let duration = asset
            .info
            .duration
            .filter(|_| asset.info.kind == MediaKind::Video)
            .ok_or_else(|| invalid("the example must be a video"))?;
        let analyze = |asset: &Asset| {
            let progress = |value| job.progress(value);
            self.ports.analyzer.analyze(asset, &job.cancel, &progress)
        };
        let analysis = match analyze(&asset) {
            Err(MediaError::NoSpeechModel) => {
                asset.info.has_audio = false;
                analyze(&asset)
            }
            result => result,
        }
        .map_err(mapping::media)?;
        let speech = asset.info.has_audio.then_some(&analysis.transcript);
        let beats = match analysis.beats {
            Some(beats) => beats,
            None => self
                .ports
                .analyzer
                .beats(&heard, &job.cancel)
                .map_err(mapping::media)?,
        };
        let id = id_of(&asset)?;
        self.save_example(&Example {
            id,
            name: Path::new(path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            project: None,
            brief: String::new(),
            profile: self.current_profile()?,
            spoken: speech.map_or_default(spoken),
            fingerprint: Fingerprint {
                tempo: domain::tempo(&beats),
                ..Fingerprint::of_video(duration, &analysis.scene_cuts, speech)
            },
        })?;
        Ok(JobOutcome::ExampleAdded { id: *id.as_uuid() })
    }
}

#[async_trait]
impl ExampleService for Core {
    async fn examples(&self) -> Result<Vec<ExampleDto>> {
        let known = self.shared.stored_examples()?;
        Ok(known.iter().map(example_mapping::example).collect())
    }

    async fn add_example(&self, path: String) -> Result<JobId> {
        let shared = Arc::clone(&self.shared);
        Ok(self.jobs.spawn(JobKind::Example, Lane::Heavy, move |job| {
            blocking(move || shared.add_example(&path, &job))
        }))
    }

    async fn forget_example(&self, id: Uuid) -> Result<()> {
        self.shared
            .ports
            .examples
            .forget_example(ExampleId::from_uuid(id))
            .map_err(mapping::storage("example"))
    }
}
