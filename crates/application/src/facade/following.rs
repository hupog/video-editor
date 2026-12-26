use super::{Shared, blocking, catalog};
use crate::drafting::Drafting;
use crate::drafting::options::{Followed, Following};
use crate::{manual, mapping, masking};
use contracts::{Result, ServiceError};
use domain::{Asset, CancelFlag, EditCommand, FaceFinder, ProjectId, Timeline};
use std::sync::Arc;

const NO_FACE: &str =
    "No se ha encontrado la cara que había que seguir. / No face to follow was found.";

pub(super) struct Followings {
    pub(super) commands: Vec<EditCommand>,
    without_face: bool,
}

impl Followings {
    pub(super) fn told(&self, summary: String) -> String {
        if self.without_face {
            format!("{summary}\n{NO_FACE}")
        } else {
            summary
        }
    }
}

impl Shared {
    pub(super) async fn follow_asked(
        &self,
        id: ProjectId,
        drafting: &Drafting,
        mut commands: Vec<EditCommand>,
        cancel: &CancelFlag,
    ) -> Result<Followings> {
        let mut followed = drafting.followed().to_vec();
        followed.sort_by_key(|asked| asked.following == Following::Mask);
        if followed.is_empty() {
            return Ok(Followings {
                commands,
                without_face: false,
            });
        }
        let assets = self.assets(id)?;
        let finder = Arc::clone(&self.ports.faces);
        let mut project = drafting.seen_from(None);
        let cancel = cancel.clone();
        blocking(move || {
            let known = catalog(&assets);
            let mut without_face = false;
            project = domain::apply(&project, &commands, &known)
                .map_err(|error| mapping::edit(&error))?;
            for asked in followed {
                if cancel.is_cancelled() {
                    return Err(ServiceError::Cancelled);
                }
                let command = match found(&project, &asked, &assets, finder.as_ref(), &cancel) {
                    Ok(Some(command)) => command,
                    Err(ServiceError::Cancelled) => return Err(ServiceError::Cancelled),
                    missed => {
                        if let Err(error) = missed {
                            tracing::warn!(%error, "a clip does not follow a face");
                        }
                        without_face = true;
                        continue;
                    }
                };
                let next = EditCommand::inside(asked.scope, vec![command]);
                project = domain::apply(&project, &next, &known)
                    .map_err(|error| mapping::edit(&error))?;
                commands.extend(next);
            }
            Ok(Followings {
                commands,
                without_face,
            })
        })
        .await
    }
}

fn found(
    project: &Timeline,
    asked: &Followed,
    assets: &[Asset],
    finder: &dyn FaceFinder,
    cancel: &CancelFlag,
) -> Result<Option<EditCommand>> {
    let opened = asked.scope.and_then(|scope| project.opened(scope));
    let timeline = opened.as_ref().unwrap_or(project);
    let Some((_, clip)) = timeline.clip(asked.clip) else {
        return Ok(None);
    };
    match asked.following {
        Following::Picture => {
            let framed = manual::framed_on_face(timeline, clip.id, assets, finder, cancel)?;
            Ok(framed.map(|transform| EditCommand::SetTransform {
                clip: clip.id,
                transform,
            }))
        }
        Following::Mask => {
            let area = masking::on_face(timeline, *clip.id.as_uuid(), assets, finder)?;
            Ok(Some(masking::placed(clip, area)))
        }
    }
}
