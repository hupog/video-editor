use super::{Change, Editor, Message, Source, Viewer};
use crate::montage::{self, Panel, failure};
use crate::source::Mark;
use crate::texts::Language;
use contracts::{ClipKind, LimitDto, MomentDto, MontageDto, PlaceMode, TimelineCommandDto};
use iced::Task;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

impl Editor {
    pub(super) fn montage_changed(
        &mut self,
        message: montage::Message,
        language: Language,
    ) -> Task<Message> {
        if let Some(error) = failure(&message) {
            let error = error.clone();
            self.fail(&error, language);
            return Task::none();
        }
        match message {
            montage::Message::Marked(mark) => self.mark_program(mark),
            montage::Message::PanelChosen(Some(Panel::Versions)) => {
                self.montage.update(message);
                return self.load_versions();
            }
            montage::Message::AttributesAccepted => return self.accept_attributes(),
            montage::Message::SaveVersion => return self.save_version(),
            montage::Message::OpenVersion(id) => return self.change(Change::OpenVersion(id)),
            montage::Message::ForgetVersion(id) => return self.forget_version(id),
            montage::Message::MarkerChosen(id) => self.choose_marker(id),
            montage::Message::MarkerTinted(tint) => return self.accept_marker(Some(tint)),
            montage::Message::MarkerAccepted => return self.accept_marker(None),
            montage::Message::TextAccepted => {
                let edit = self.montage.accept_text();
                return self.montage_edit(edit);
            }
            montage::Message::RateAccepted => {
                let clip = self.only_chosen().cloned();
                let edit = clip.and_then(|clip| self.montage.accept_rate(&clip));
                return self.montage_edit(edit);
            }
            montage::Message::SplitScenes(clip) => return self.change(Change::SplitScenes(clip)),
            montage::Message::FindSource(clip) => return self.find_source(clip),
            montage::Message::SourceFound(Ok(moment)) => self.show_source(moment, language),
            montage::Message::FindUse => return self.find_use(),
            montage::Message::UsesFound(Ok(uses)) => self.show_use(&uses, language),
            montage::Message::Replace(clip) => return self.replace(clip),
            montage::Message::ClearMarked(close) => return self.clear_marked(close),
            montage::Message::LimitToClips => {
                self.montage.limit = Some(LimitDto::Clips(self.selected()));
                self.selection.clear();
                self.inspect();
                self.cache.clear();
            }
            montage::Message::LimitToMarks => {
                self.montage.limit =
                    self.montage
                        .range()
                        .map(|(start_ticks, end_ticks)| LimitDto::Range {
                            start_ticks,
                            end_ticks,
                        });
            }
            other => self.montage.update(other),
        }
        Task::none()
    }

    fn montage_edit(&mut self, edit: Option<MontageDto>) -> Task<Message> {
        edit.map_or_else(Task::none, |edit| self.apply(vec![edit.into()]))
    }

    pub(super) fn mark_program(&mut self, mark: Mark) {
        self.montage.mark(mark, self.playhead);
        self.cache.clear();
    }

    fn accept_attributes(&mut self) -> Task<Message> {
        let clips = self.selected();
        let groups = self.montage.groups.iter().copied().collect();
        let edit = match (self.montage.panel, self.clipboard.clone()) {
            (Some(Panel::Paste), Some(content)) => MontageDto::PasteAttributes {
                content,
                clips,
                groups,
            },
            (Some(Panel::Clear), _) => MontageDto::ClearAttributes { clips, groups },
            _ => return Task::none(),
        };
        self.montage.panel = None;
        self.montage_edit(Some(edit))
    }

    fn load_versions(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(async move { services.versions(id).await }, |found| {
            Message::Montage(montage::Message::VersionsLoaded(found))
        })
    }

    fn save_version(&self) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let (id, name) = (self.project.id, self.montage.version_name.clone());
        Task::perform(
            async move { services.save_version(id, name).await },
            |saved| Message::Montage(montage::Message::VersionSaved(saved)),
        )
    }

    fn forget_version(&self, version: Uuid) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let id = self.project.id;
        Task::perform(
            async move { services.forget_version(id, version).await },
            move |done| Message::Montage(montage::Message::VersionForgotten(version, done)),
        )
    }

    fn choose_marker(&mut self, id: Uuid) {
        let found = self
            .timeline
            .iter()
            .flat_map(|timeline| &timeline.markers)
            .find(|marker| marker.id == id)
            .cloned();
        if let Some(marker) = found {
            self.montage.write_marker(&marker);
            self.seek_program(marker.at_ticks);
        }
    }

    fn accept_marker(&mut self, tint: Option<Option<contracts::TintDto>>) -> Task<Message> {
        let edit = self
            .timeline
            .as_ref()
            .and_then(|timeline| self.montage.marker_edit(timeline, tint));
        self.montage_edit(edit)
    }

    pub(super) fn only_chosen(&self) -> Option<&contracts::ClipDto> {
        let only = self.inspected.as_ref()?.clip;
        self.clips()
            .find(|(_, clip)| clip.id == only)
            .map(|(_, clip)| clip)
    }

    fn find_source(&self, clip: Uuid) -> Task<Message> {
        let services = Arc::clone(&self.services);
        let (id, at) = (self.project.id, self.playhead);
        Task::perform(
            async move { services.source_moment(id, clip, at).await },
            |found| Message::Montage(montage::Message::SourceFound(found)),
        )
    }

    fn show_source(&mut self, moment: MomentDto, language: Language) {
        let found = self.assets.iter().find(|asset| asset.id == moment.id);
        if let Some(asset) = found {
            let still = super::STILL_SECONDS * contracts::TICKS_PER_SECOND;
            let mut source = Source::new(asset, still);
            source.position = moment.at_ticks.clamp(0, source.duration);
            self.source = Some(source);
            self.watch_source(true, language);
        }
    }

    pub(super) fn find_match(&mut self) -> Task<Message> {
        if self.watching_source() {
            return self.find_use();
        }
        let at = self.playhead;
        let is_here = |clip: &contracts::ClipDto| {
            clip.contains(at) && matches!(clip.kind, ClipKind::Asset { .. }) && !clip.disabled
        };
        let here: Vec<_> = self
            .clips()
            .filter(|(_, clip)| is_here(clip))
            .map(|(_, clip)| clip.id)
            .collect();
        let found = here
            .iter()
            .find(|clip| self.selection.contains(clip))
            .or_else(|| here.last());
        found.map_or_else(Task::none, |clip| self.find_source(*clip))
    }

    fn find_use(&self) -> Task<Message> {
        let Some(source) = &self.source else {
            return Task::none();
        };
        let services = Arc::clone(&self.services);
        let (id, asset, at) = (self.project.id, source.asset, source.position);
        Task::perform(
            async move { services.moments_of(id, asset, at).await },
            |found| Message::Montage(montage::Message::UsesFound(found)),
        )
    }

    fn show_use(&mut self, uses: &[MomentDto], language: Language) {
        let next = uses
            .iter()
            .find(|moment| moment.at_ticks > self.playhead)
            .or_else(|| uses.first());
        let Some(moment) = next else {
            let missing = language.pick(
                "Este fotograma no se usa en el montaje.",
                "This frame is not used in the edit.",
            );
            self.notice = Some(missing.into());
            return;
        };
        self.watch_source(false, language);
        self.seek_program(moment.at_ticks);
        self.selection = self.with_groups(HashSet::from([moment.id]));
        self.inspect();
        self.cache.clear();
    }

    fn replace(&mut self, clip: Uuid) -> Task<Message> {
        let edit = self.source.as_ref().map(|source| MontageDto::Replace {
            clip,
            asset: source.asset,
            source_start_ticks: source.range().0,
        });
        self.montage_edit(edit)
    }

    pub(super) fn clear_marked(&mut self, close: bool) -> Task<Message> {
        let Some((start_ticks, end_ticks)) = self.montage.range() else {
            return Task::none();
        };
        self.montage.mark(Mark::Clear, 0);
        if close {
            self.next_playhead = Some(start_ticks);
        }
        self.montage_edit(Some(MontageDto::ClearRange {
            start_ticks,
            end_ticks,
            close,
        }))
    }

    pub(super) fn place_range(&mut self, source: &Source, mode: PlaceMode) -> Task<Message> {
        let playhead = self.next_playhead.unwrap_or(self.playhead);
        let marks = (self.montage.start, self.montage.end);
        let placed = montage::three_points(source.marks(), marks, playhead);
        self.montage.mark(Mark::Clear, 0);
        self.cache.clear();
        self.next_playhead = Some(placed.at + placed.length);
        self.apply(vec![TimelineCommandDto::PlaceAsset {
            asset: source.asset,
            source_start_ticks: placed.source_start,
            duration_ticks: placed.length,
            track: None,
            at_ticks: placed.at,
            mode,
        }])
    }

    pub(super) fn with_groups(&self, chosen: HashSet<Uuid>) -> HashSet<Uuid> {
        let groups: HashSet<_> = self
            .clips()
            .filter(|(_, clip)| chosen.contains(&clip.id))
            .filter_map(|(_, clip)| clip.details.group)
            .collect();
        let partners = self
            .clips()
            .filter(|(_, clip)| {
                clip.details
                    .group
                    .is_some_and(|group| groups.contains(&group))
            })
            .map(|(_, clip)| clip.id);
        partners.chain(chosen.iter().copied()).collect()
    }

    pub(super) fn freeze_here(&mut self) -> Task<Message> {
        let at_ticks = self.playhead;
        let here: Vec<_> = self
            .clips()
            .filter(|(track, clip)| {
                track.kind == contracts::TrackType::Video
                    && !track.locked
                    && clip.contains(at_ticks)
                    && !clip.details.still
                    && clip.source_at(0).is_some()
            })
            .map(|(_, clip)| clip.id)
            .collect();
        let clip = here
            .iter()
            .find(|clip| self.selection.contains(clip))
            .or_else(|| here.last())
            .copied();
        self.montage_edit(clip.map(|clip| MontageDto::Freeze {
            clip,
            at_ticks,
            duration_ticks: montage::FREEZE_TICKS,
        }))
    }

    pub(super) const fn program_is_shown(&self) -> bool {
        matches!(self.viewer, Viewer::Program)
    }
}
