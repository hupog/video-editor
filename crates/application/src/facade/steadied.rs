use super::{Shared, blocking, catalog, view};
use crate::drafting::Drafting;
use crate::jobs::JobHandle;
use crate::{mapping, steadying};
use contracts::{JobOutcome, Result, ServiceError};
use domain::{CancelFlag, ClipId, EditCommand, Origin, ProjectId};
use std::sync::Arc;

const NOT_STEADIED: &str =
    "No se ha podido medir el temblor de algún clip. / The shake of a clip could not be measured.";
const TOO_SHAKY: &str = "Algún clip se mueve demasiado y conserva parte del temblor. / A clip moves too much and keeps some shake.";

pub(super) struct Steadying {
    pub(super) commands: Vec<EditCommand>,
    note: Option<&'static str>,
}

impl Steadying {
    pub(super) fn told(&self, summary: String) -> String {
        match self.note {
            Some(note) => format!("{summary}\n{note}"),
            None => summary,
        }
    }
}

impl Shared {
    pub(super) fn stabilise(
        &self,
        id: ProjectId,
        clip: ClipId,
        strength: f32,
        job: &JobHandle,
    ) -> Result<JobOutcome> {
        let (scope, timeline) = self.around(id, clip)?;
        let assets = self.assets(id)?;
        let filmed = steadying::filmed(&timeline, clip, &assets)?;
        let path = if timeline.is_camera_known(filmed.0) {
            None
        } else {
            let progress = |value| job.progress(value);
            let meter = self.ports.camera.as_ref();
            Some(steadying::measured(filmed, meter, &job.cancel, &progress)?)
        };
        let command = EditCommand::Stabilise {
            clip,
            strength: Some(strength),
            path,
        };
        let commands = EditCommand::inside(scope, vec![command]);
        let revision = self.with_history(id, |history| Ok(history.revision()))?;
        self.edit(id, revision, &commands, Origin::User)?;
        let is_too_shaky = self.with_history(id, |history| {
            let timeline = view(history, scope);
            let steady = timeline.clip(clip).and_then(|(_, clip)| clip.steady);
            Ok(steady.is_some_and(domain::Steady::is_at_the_limit))
        })?;
        Ok(JobOutcome::Stabilised { is_too_shaky })
    }

    pub(super) async fn steady_asked(
        &self,
        id: ProjectId,
        drafting: &Drafting,
        cancel: &CancelFlag,
    ) -> Result<Steadying> {
        let before = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let mut project = drafting.seen_from(None);
        let asked = steadying::unmeasured(&before, &project);
        if asked.is_empty() {
            return Ok(Steadying {
                commands: Vec::new(),
                note: None,
            });
        }
        let (assets, meter) = (self.assets(id)?, Arc::clone(&self.ports.camera));
        let cancel = cancel.clone();
        blocking(move || {
            let known = catalog(&assets);
            let mut done = Steadying {
                commands: Vec::new(),
                note: None,
            };
            for own in asked {
                let opened = own.scope.and_then(|scope| project.opened(scope));
                let timeline = opened.as_ref().unwrap_or(&project);
                let found = steadying::filmed(timeline, own.clip, &assets).and_then(|filmed| {
                    if timeline.is_camera_known(filmed.0) {
                        return Ok(None);
                    }
                    steadying::measured(filmed, meter.as_ref(), &cancel, &|_| {}).map(Some)
                });
                let path = match found {
                    Ok(path) => path,
                    Err(ServiceError::Cancelled) => return Err(ServiceError::Cancelled),
                    Err(error) => {
                        tracing::warn!(%error, "a clip is not stabilised");
                        done.note = Some(NOT_STEADIED);
                        continue;
                    }
                };
                let command = EditCommand::Stabilise {
                    clip: own.clip,
                    strength: Some(own.strength),
                    path,
                };
                let next = EditCommand::inside(own.scope, vec![command]);
                project = domain::apply(&project, &next, &known)
                    .map_err(|error| mapping::edit(&error))?;
                let opened = own.scope.and_then(|scope| project.opened(scope));
                let steady = opened
                    .as_ref()
                    .unwrap_or(&project)
                    .clip(own.clip)
                    .and_then(|(_, clip)| clip.steady);
                if steady.is_some_and(domain::Steady::is_at_the_limit) {
                    done.note = done.note.or(Some(TOO_SHAKY));
                }
                done.commands.extend(next);
            }
            Ok(done)
        })
        .await
    }
}
