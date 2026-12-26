use super::{Change, Editor, Message};
use crate::coloring::Message as Coloring;
use crate::texts::Language;
use crate::timeline::clock;
use contracts::{
    ClipKind, ColorChangeDto, ColorStepDto, CompareDto, TimelineCommandDto, TrackType,
};
use iced::Task;
use std::sync::Arc;
use uuid::Uuid;

impl Editor {
    pub(super) fn load_colors(&self) -> Task<Message> {
        self.color_task(None)
    }

    fn color_task(&self, change: Option<Coloring>) -> Task<Message> {
        let (services, project) = (Arc::clone(&self.services), self.project.id);
        let clip = self.inspected.as_ref().map(|own| own.clip);
        let playhead = self.playhead;
        let (name, still) = (self.coloring.name.clone(), self.coloring.still_name.clone());
        let work = async move {
            match (change, clip) {
                (Some(Coloring::Save), Some(clip)) => {
                    services.save_color_look(project, clip, name).await?;
                }
                (Some(Coloring::Forget(name)), _) => services.forget_color_look(name).await?,
                (Some(Coloring::KeepStill), _) => {
                    services.save_still(project, still, playhead).await?;
                }
                (Some(Coloring::ForgetStill(name)), _) => {
                    services.forget_still(project, name).await?;
                }
                _ => {}
            }
            Ok((
                services.color_looks().await?,
                services.stills(project).await?,
            ))
        };
        Task::perform(work, |result| Message::Coloring(Coloring::Loaded(result)))
    }

    pub(super) fn colored(&self) -> Vec<Uuid> {
        let chosen = |own: &Uuid| self.selection.contains(own);
        self.clips()
            .filter(|(track, clip)| {
                let is_graded = !matches!(clip.kind, ClipKind::Title { .. });
                track.kind == TrackType::Video && is_graded && chosen(&clip.id)
            })
            .map(|(_, clip)| clip.id)
            .collect()
    }

    fn change_color(&mut self, clips: Vec<Uuid>, change: ColorChangeDto) -> Task<Message> {
        if clips.is_empty() {
            return Task::none();
        }
        self.apply(vec![TimelineCommandDto::ChangeColor { clips, change }])
    }

    fn set_steps(&mut self, steps: Vec<ColorStepDto>) -> Task<Message> {
        let clip = self.inspected.as_ref().map(|own| own.clip);
        let clips = clip.into_iter().collect();
        self.change_color(clips, ColorChangeDto::Steps { steps })
    }

    fn known_steps(&self) -> Vec<ColorStepDto> {
        let inspected = self.inspected.as_ref();
        inspected.map_or_else(Vec::new, |own| own.color_steps().to_vec())
    }

    pub(super) fn watch_scopes(&mut self) {
        let is_visible = self.scopes.is_some() && self.inspected.is_some();
        if self.coloring.watching != is_visible {
            self.coloring.watching = is_visible;
            self.surface.watch_colors(is_visible);
        }
    }

    pub(super) fn settle_colors(&mut self) {
        self.watch_scopes();
        self.coloring.draft = None;
        let steps = self.known_steps();
        let is_gone =
            |id: Option<Uuid>| id.is_some_and(|id| !steps.iter().any(|step| step.id == id));
        if is_gone(self.coloring.shown) {
            self.coloring.shown = None;
            self.services.show_tone(None);
        }
        if is_gone(self.coloring.picking) {
            self.coloring.picking = None;
        }
        let selected = &self.selection;
        let others = self.clips().filter(|(track, clip)| {
            let is_media = matches!(clip.kind, ClipKind::Asset { .. } | ClipKind::Nested { .. });
            track.kind == TrackType::Video && is_media && !selected.contains(&clip.id)
        });
        let others = others.map(|(_, clip)| {
            let name = match clip.kind {
                ClipKind::Asset { asset_id, .. } => self.names.get(&asset_id),
                _ => None,
            };
            let at = clock(clip.start_ticks);
            (
                clip.id,
                name.map_or(at.clone(), |name| format!("{name} · {at}")),
            )
        });
        self.coloring.others = others.collect();
        self.share_colors();
    }

    fn share_colors(&mut self) {
        if let Some(inspected) = &mut self.inspected {
            inspected.set_coloring(self.coloring.clone());
        }
    }

    pub(super) fn stop_comparing(&mut self) -> Task<Message> {
        if self.coloring.shown.take().is_some() {
            self.services.show_tone(None);
        }
        self.coloring.picking = None;
        if self.coloring.compared.is_none() {
            return Task::none();
        }
        self.compare(None)
    }

    fn compare(&mut self, compared: Option<CompareDto>) -> Task<Message> {
        self.coloring.compared.clone_from(&compared);
        self.share_colors();
        let (services, project) = (Arc::clone(&self.services), self.project.id);
        Task::perform(
            async move { services.compare_color(project, compared).await },
            |result| Message::Coloring(Coloring::Compared(result)),
        )
    }

    pub(super) fn coloring_changed(
        &mut self,
        message: Coloring,
        language: Language,
    ) -> Task<Message> {
        let mut task = Task::none();
        match message {
            Coloring::Loaded(Ok((looks, stills))) => {
                self.coloring.looks = looks;
                self.coloring.stills = stills;
                self.coloring.name.clear();
                self.coloring.still_name.clear();
            }
            Coloring::Loaded(Err(error)) | Coloring::Picked(_, _, Err(error)) => {
                self.fail(&error, language);
            }
            Coloring::Compared(Err(error)) => {
                self.coloring.compared = None;
                self.fail(&error, language);
            }
            Coloring::Compared(Ok(())) => {}
            Coloring::Moved(steps) => self.coloring.draft = Some(steps),
            Coloring::Settled => {
                if let Some(steps) = self.coloring.draft.clone() {
                    return self.set_steps(steps);
                }
            }
            Coloring::Chosen(steps) => {
                let known = self.known_steps();
                let added = steps
                    .iter()
                    .find(|step| !known.iter().any(|own| own.id == step.id));
                if let Some(added) = added {
                    self.coloring.opened = Some(added.id);
                }
                self.coloring.draft = Some(steps.clone());
                self.share_colors();
                return self.set_steps(steps);
            }
            Coloring::Opened(step) => self.coloring.opened = step,
            Coloring::Line(line) => self.coloring.choose_line(line),
            Coloring::Unfolded(part) => self.coloring.unfold(part),
            Coloring::Shown(step) => {
                self.coloring.shown = step;
                self.services.show_tone(step);
            }
            Coloring::Picking(step) => {
                self.coloring.picking = step;
                self.services.pause();
            }
            Coloring::Aimed(aim) => self.coloring.aim = aim,
            Coloring::PickedAt(place) => task = self.pick(place),
            Coloring::Picked(clip, step, Ok(tone)) => {
                let is_same = self.inspected.as_ref().is_some_and(|own| own.clip == clip);
                let mut steps = self.known_steps();
                let found = steps.iter_mut().find(|own| own.id == step);
                if let Some(found) = found.filter(|_| is_same) {
                    found.tone = Some(tone);
                    return self.set_steps(steps);
                }
            }
            Coloring::Strength(strength) => self.coloring.strength = strength,
            Coloring::Named(name) => self.coloring.name = name,
            Coloring::StillNamed(name) => self.coloring.still_name = name,
            Coloring::Use(content) => {
                let strength = self.coloring.strength / 100.0;
                let clips = self.colored();
                return self.change_color(clips, ColorChangeDto::UseLook { content, strength });
            }
            Coloring::Camera(camera) => {
                let clips = self.colored();
                return self.change_color(clips, ColorChangeDto::SetCamera { camera });
            }
            Coloring::Compare(compared) => return self.compare(compared),
            Coloring::Follow(step) => return self.measure(Some(step), language),
            Coloring::Balance => return self.measure(None, language),
            Coloring::Match(source) => {
                self.notice = Some(measuring(language));
                return self.change(Change::MatchColor(self.colored(), source));
            }
            change @ (Coloring::Save
            | Coloring::Forget(_)
            | Coloring::KeepStill
            | Coloring::ForgetStill(_)) => return self.color_task(Some(change)),
        }
        self.share_colors();
        task
    }

    fn measure(&mut self, follows: Option<Uuid>, language: Language) -> Task<Message> {
        let Some(clip) = self.inspected.as_ref().map(|own| own.clip) else {
            return Task::none();
        };
        if let Some(step) = follows {
            let searching = language.pick("Buscando la cara…", "Looking for the face…");
            self.notice = Some(searching.into());
            return self.change(Change::FollowWithStep(clip, step));
        }
        self.notice = Some(measuring(language));
        self.change(Change::BalanceColor(clip, self.playhead))
    }

    fn pick(&mut self, place: [f32; 2]) -> Task<Message> {
        self.coloring.aim = place;
        let step = self.coloring.picking.take();
        let clip = self.inspected.as_ref().map(|own| own.clip);
        let (Some(step), Some(clip)) = (step, clip) else {
            return Task::none();
        };
        let (services, project) = (Arc::clone(&self.services), self.project.id);
        let playhead = self.playhead;
        Task::perform(
            async move { services.tone_at(project, clip, step, playhead, place).await },
            move |result| Message::Coloring(Coloring::Picked(clip, step, result)),
        )
    }
}

fn measuring(language: Language) -> String {
    language
        .pick("Midiendo el color…", "Measuring the color…")
        .into()
}
