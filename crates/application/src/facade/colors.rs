use super::{Core, Shared, blocking, catalog, view};
use crate::colors::{self, Assets, clip_id};
use crate::drafting::Drafting;
use crate::drafting::colors::Wanted;
use crate::mapping::{self, invalid, storage};
use crate::masking;
use async_trait::async_trait;
use contracts::{
    ColorLookDto, ColorService, ColorSourceDto, CompareDto, Result, ServiceError, StillDto,
    TimelineDto, ToneDto,
};
use domain::{
    ClipId, ColorLook, ColorMeasure, ColorStepId, Compared, Comparison, EditCommand, Origin,
    ProjectId, Revision, SequenceId, Still, TimeCode, Timeline,
};
use std::sync::Arc;
use uuid::Uuid;

const MOST_STILLS: usize = 30;
const NOT_MEASURED: &str =
    "No se ha podido medir el color de algún clip. / The color of some clip could not be measured.";

struct Opened {
    revision: Revision,
    scope: Option<SequenceId>,
    timeline: Arc<Timeline>,
    assets: Assets,
}

fn is_named(name: &str) -> impl Fn(&str) -> bool {
    let wanted = name.trim().to_lowercase();
    move |known| known.to_lowercase() == wanted
}

fn missing(entity: &str) -> ServiceError {
    ServiceError::NotFound {
        entity: entity.into(),
    }
}

pub(super) fn checked(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(invalid("the name is empty or too long"));
    }
    Ok(name)
}

impl Shared {
    pub(super) fn color_looks(&self) -> Result<Vec<ColorLook>> {
        let saved = self.ports.settings.color_looks();
        saved.map_err(storage("settings"))
    }

    pub(super) fn stills(&self, id: ProjectId) -> Result<Vec<Still>> {
        let saved = self.ports.settings.stills(id);
        saved.map_err(storage("settings"))
    }

    fn still(&self, id: ProjectId, name: &str) -> Result<Still> {
        let is_wanted = is_named(name);
        let mut known = self.stills(id)?.into_iter();
        known
            .find(|still| is_wanted(&still.name))
            .ok_or_else(|| missing("still"))
    }

    fn by_id(&self, id: ProjectId) -> Result<Assets> {
        let assets = self.assets(id)?.into_iter();
        Ok(assets.map(|asset| (asset.id, asset)).collect())
    }

    fn opened(&self, id: ProjectId, clip: ClipId) -> Result<Opened> {
        let assets = self.by_id(id)?;
        self.with_history(id, |history| {
            let scope = history.timeline().sequence_with(clip);
            Ok(Opened {
                revision: history.revision(),
                scope,
                timeline: view(history, scope),
                assets,
            })
        })
    }

    fn change_color(
        &self,
        id: ProjectId,
        opened: &Opened,
        commands: Vec<EditCommand>,
    ) -> Result<Arc<TimelineDto>> {
        let commands = EditCommand::inside(opened.scope, commands);
        self.edit(id, opened.revision, &commands, Origin::User)
    }

    fn balance(&self, id: ProjectId, clip: Uuid, at: TimeCode) -> Result<Arc<TimelineDto>> {
        let opened = self.opened(id, clip_id(clip))?;
        let (preview, timeline) = (self.ports.preview.as_ref(), &opened.timeline);
        let command = colors::balanced(preview, timeline, &opened.assets, clip, Some(at))?;
        self.change_color(id, &opened, vec![command])
    }

    fn goal(&self, id: ProjectId, source: &ColorSourceDto) -> Result<ColorMeasure> {
        let preview = self.ports.preview.as_ref();
        match source {
            ColorSourceDto::Clip(clip) => {
                let opened = self.opened(id, clip_id(*clip))?;
                colors::seen_color(preview, &opened.timeline, &opened.assets, *clip)
            }
            ColorSourceDto::Still(name) => {
                colors::still_color(preview, &self.still(id, name)?, &self.by_id(id)?)
            }
        }
    }

    fn match_clips(
        &self,
        id: ProjectId,
        clips: &[Uuid],
        source: &ColorSourceDto,
    ) -> Result<Arc<TimelineDto>> {
        let first = clips
            .first()
            .ok_or_else(|| invalid("no clips were chosen"))?;
        if matches!(source, ColorSourceDto::Clip(clip) if clips.contains(clip)) {
            return Err(invalid("a clip cannot be matched to itself"));
        }
        let goal = self.goal(id, source)?;
        let opened = self.opened(id, clip_id(*first))?;
        let preview = self.ports.preview.as_ref();
        let commands = clips
            .iter()
            .map(|clip| colors::matched(preview, &opened.timeline, &opened.assets, *clip, &goal));
        let commands = commands.collect::<Result<_>>()?;
        self.change_color(id, &opened, commands)
    }

    fn follow_step(&self, id: ProjectId, clip: Uuid, step: Uuid) -> Result<Arc<TimelineDto>> {
        let opened = self.opened(id, clip_id(clip))?;
        let assets: Vec<_> = opened.assets.values().cloned().collect();
        let faces = self.ports.faces.as_ref();
        let area = masking::on_face(&opened.timeline, clip, &assets, faces)?;
        let step = ColorStepId::from_uuid(step);
        let command = colors::followed(colors::pictured(&opened.timeline, clip)?, step, area)?;
        self.change_color(id, &opened, vec![command])
    }

    fn save_still(&self, id: ProjectId, name: &str, at: TimeCode) -> Result<()> {
        let name = checked(name)?;
        let scope = self.scope(id);
        let timeline = self.with_history(id, |history| Ok(view(history, scope)))?;
        if at < TimeCode::ZERO || at >= timeline.duration() {
            return Err(invalid("there is no picture at that time"));
        }
        let still = Still {
            name: name.into(),
            at: timeline.canvas().frame_rate.snap(at),
            timeline: Timeline::clone(&timeline),
        };
        let is_same = is_named(name);
        let saved = self.ports.settings.change_stills(id, &mut |stills| {
            stills.retain(|known| !is_same(&known.name));
            stills.push(still.clone());
            stills.len() <= MOST_STILLS
        });
        if saved.map_err(storage("settings"))? {
            Ok(())
        } else {
            Err(invalid("a project keeps up to 30 stills"))
        }
    }

    fn comparison(&self, id: ProjectId, compared: CompareDto) -> Result<Comparison> {
        let with = match compared.still {
            None => Compared::WithoutColor,
            Some(name) => Compared::Still(Arc::new(self.still(id, &name)?), self.by_id(id)?),
        };
        Ok(Comparison {
            with,
            split: compared.split.clamp(0.0, 1.0),
        })
    }

    pub(super) async fn color_asked(
        self: &Arc<Self>,
        id: ProjectId,
        drafting: &Drafting,
        commands: &[EditCommand],
    ) -> Result<(Vec<EditCommand>, Option<&'static str>)> {
        let asked = drafting.recolored().to_vec();
        if asked.is_empty() {
            return Ok((Vec::new(), None));
        }
        let assets = self.by_id(id)?;
        let known = catalog(&self.assets(id)?);
        let mut project = domain::apply(&drafting.seen_from(None), commands, &known)
            .map_err(|error| mapping::edit(&error))?;
        let shared = Arc::clone(self);
        blocking(move || {
            let preview = shared.ports.preview.as_ref();
            let mut added = Vec::new();
            let mut note = None;
            for own in asked {
                let opened = own.scope.and_then(|scope| project.opened(scope));
                let timeline = opened.as_ref().unwrap_or(&project);
                let clip = *own.clip.as_uuid();
                let goal = match &own.wanted {
                    Wanted::Balance => None,
                    Wanted::Clip(other) => {
                        let other = *other.as_uuid();
                        Some(colors::seen_color(preview, timeline, &assets, other))
                    }
                    Wanted::Still(name) => Some(
                        shared
                            .still(id, name)
                            .and_then(|still| colors::still_color(preview, &still, &assets)),
                    ),
                };
                let command = match goal {
                    None => colors::balanced(preview, timeline, &assets, clip, None),
                    Some(goal) => goal
                        .and_then(|goal| colors::matched(preview, timeline, &assets, clip, &goal)),
                };
                let command = match command {
                    Ok(command) => command,
                    Err(error) => {
                        tracing::warn!(%error, "the color of a clip was not measured");
                        note = Some(NOT_MEASURED);
                        continue;
                    }
                };
                let next = EditCommand::inside(own.scope, vec![command]);
                project = domain::apply(&project, &next, &known)
                    .map_err(|error| mapping::edit(&error))?;
                added.extend(next);
            }
            Ok((added, note))
        })
        .await
    }
}

#[async_trait]
impl ColorService for Core {
    async fn color_looks(&self) -> Result<Vec<ColorLookDto>> {
        colors::looks(&self.shared.color_looks()?)
    }

    async fn save_color_look(&self, project: Uuid, clip: Uuid, name: String) -> Result<()> {
        let name = checked(&name)?;
        if colors::named_look(&[], name).is_some() {
            return Err(invalid("a ready look already has that name"));
        }
        let opened = self
            .shared
            .opened(ProjectId::from_uuid(project), clip_id(clip))?;
        let look = ColorLook::of(name, colors::pictured(&opened.timeline, clip)?)
            .ok_or_else(|| invalid("the clip has no color changes"))?;
        let is_same = is_named(name);
        let settings = &self.shared.ports.settings;
        let saved = settings.change_color_looks(&mut |looks| {
            looks.retain(|known| !is_same(&known.name));
            looks.push(look.clone());
            true
        });
        saved.map(|_| ()).map_err(storage("settings"))
    }

    async fn forget_color_look(&self, name: String) -> Result<()> {
        let is_same = is_named(&name);
        let settings = &self.shared.ports.settings;
        let forgotten = settings.change_color_looks(&mut |looks| {
            let before = looks.len();
            looks.retain(|known| !is_same(&known.name));
            looks.len() < before
        });
        if forgotten.map_err(storage("settings"))? {
            Ok(())
        } else {
            Err(missing("color look"))
        }
    }

    async fn tone_at(
        &self,
        project: Uuid,
        clip: Uuid,
        step: Uuid,
        at_ticks: i64,
        place: [f32; 2],
    ) -> Result<ToneDto> {
        let shared = Arc::clone(&self.shared);
        blocking(move || {
            let opened = shared.opened(ProjectId::from_uuid(project), clip_id(clip))?;
            colors::tone_at(
                shared.ports.preview.as_ref(),
                &opened.timeline,
                &opened.assets,
                (clip, step),
                (TimeCode::from_ticks(at_ticks), place),
            )
        })
        .await
    }

    async fn balance_color(
        &self,
        project: Uuid,
        clip: Uuid,
        at_ticks: i64,
    ) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        blocking(move || shared.balance(id, clip, TimeCode::from_ticks(at_ticks))).await
    }

    async fn match_color(
        &self,
        project: Uuid,
        clips: Vec<Uuid>,
        source: ColorSourceDto,
    ) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        blocking(move || shared.match_clips(id, &clips, &source)).await
    }

    async fn follow_with_step(
        &self,
        project: Uuid,
        clip: Uuid,
        step: Uuid,
    ) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.follow_step(ProjectId::from_uuid(project), clip, step)).await
    }

    async fn stills(&self, project: Uuid) -> Result<Vec<StillDto>> {
        let stills = self.shared.stills(ProjectId::from_uuid(project))?;
        let shown = |still: Still| StillDto {
            name: still.name,
            at_ticks: still.at.ticks(),
        };
        Ok(stills.into_iter().map(shown).collect())
    }

    async fn save_still(&self, project: Uuid, name: String, at_ticks: i64) -> Result<()> {
        let (id, at) = (
            ProjectId::from_uuid(project),
            TimeCode::from_ticks(at_ticks),
        );
        self.shared.save_still(id, &name, at)
    }

    async fn forget_still(&self, project: Uuid, name: String) -> Result<()> {
        let id = ProjectId::from_uuid(project);
        let is_same = is_named(&name);
        let settings = &self.shared.ports.settings;
        let forgotten = settings.change_stills(id, &mut |stills| {
            let before = stills.len();
            stills.retain(|known| !is_same(&known.name));
            stills.len() < before
        });
        if forgotten.map_err(storage("settings"))? {
            Ok(())
        } else {
            Err(missing("still"))
        }
    }

    async fn compare_color(&self, project: Uuid, compared: Option<CompareDto>) -> Result<()> {
        let id = ProjectId::from_uuid(project);
        let comparison = compared.map(|own| self.shared.comparison(id, own));
        let comparison = comparison.transpose()?;
        if let Some(player) = &self.shared.ports.player {
            player.compare(comparison);
        }
        Ok(())
    }

    fn show_tone(&self, step: Option<Uuid>) {
        if let Some(player) = &self.shared.ports.player {
            player.reveal(step.map(ColorStepId::from_uuid));
        }
    }
}
