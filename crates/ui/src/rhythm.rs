use crate::SharedServices;
use crate::focus::{self, button};
use crate::style;
use crate::texts::Language;
use contracts::{
    BeatsDto, ClipDto, ClipKind, FoundPausesDto, PausesDto, Result, TICKS_PER_SECOND, TimelineDto,
    TrackDto, TrackType,
};
use iced::widget::{container, row, text};
use iced::{Center, Element, Fill, Task};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

pub(crate) type Beats = HashMap<Uuid, Vec<i64>>;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Measured(Uuid, Result<BeatsDto>),
    Found(PausesDto, Result<FoundPausesDto>),
    Toggled(PausesDto),
    Remove,
    Closed,
}

struct Proposal {
    clips: Vec<Uuid>,
    pauses: PausesDto,
    found: Option<FoundPausesDto>,
}

#[derive(Default)]
pub(crate) struct Rhythm {
    pub(crate) beats: Beats,
    asked: HashSet<Uuid>,
    proposal: Option<Proposal>,
}

pub(crate) struct Removal {
    pub(crate) revision: u64,
    pub(crate) clips: Vec<Uuid>,
    pub(crate) pauses: PausesDto,
}

fn music(track: &TrackDto, clip: &ClipDto) -> Option<(Uuid, i64)> {
    match clip.kind {
        ClipKind::Asset {
            asset_id,
            source_start_ticks,
        } if track.kind == TrackType::Audio && clip.link_id.is_none() => {
            Some((asset_id, source_start_ticks))
        }
        _ => None,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "a beat of a song stays far below the limit"
)]
pub(crate) fn beats_in(beats: &Beats, track: &TrackDto, clip: &ClipDto) -> Vec<i64> {
    let Some((asset, source_start)) = music(track, clip) else {
        return Vec::new();
    };
    let speed = f64::from(clip.speed_percent) / 100.0;
    if speed <= 0.0 {
        return Vec::new();
    }
    let known = beats.get(&asset).into_iter().flatten();
    if !clip.details.is_steady() {
        let mut heard: Vec<_> = known
            .filter_map(|beat| Some(clip.start_ticks + clip.elapsed_at(*beat)?))
            .collect();
        heard.sort_unstable();
        return heard;
    }
    known
        .map(|beat| ((beat - source_start) as f64 / speed) as i64)
        .filter(|elapsed| (0..clip.duration_ticks).contains(elapsed))
        .map(|elapsed| clip.start_ticks + elapsed)
        .collect()
}

pub(crate) fn beats_heard<'a>(
    beats: &'a Beats,
    timeline: &'a TimelineDto,
) -> impl Iterator<Item = (&'a ClipDto, i64)> {
    let tracks = timeline.tracks.iter().filter(|track| !track.muted);
    let clips = tracks.flat_map(|track| track.clips.iter().map(move |clip| (track, clip)));
    clips
        .filter(|(_, clip)| !clip.disabled)
        .flat_map(|(track, clip)| {
            let shown = beats_in(beats, track, clip).into_iter();
            shown.map(move |beat| (clip, beat))
        })
}

impl Rhythm {
    pub(crate) fn measure(
        &mut self,
        services: &SharedServices,
        project: Uuid,
        timeline: &TimelineDto,
    ) -> Task<Message> {
        let clips = timeline.tracks.iter().flat_map(|track| {
            track
                .clips
                .iter()
                .filter_map(move |clip| music(track, clip))
        });
        let new: Vec<_> = clips
            .map(|(asset, _)| asset)
            .filter(|asset| self.asked.insert(*asset))
            .collect();
        Task::batch(new.into_iter().map(|asset| {
            let services = Arc::clone(services);
            Task::perform(
                async move { services.beats(project, asset).await },
                move |result| Message::Measured(asset, result),
            )
        }))
    }

    pub(crate) fn measured(&mut self, asset: Uuid, found: BeatsDto) {
        self.beats.insert(asset, found.at_ticks);
    }

    pub(crate) fn propose(
        &mut self,
        services: &SharedServices,
        project: Uuid,
        clips: Vec<Uuid>,
        pauses: PausesDto,
    ) -> Task<Message> {
        self.proposal = Some(Proposal {
            clips: clips.clone(),
            pauses,
            found: None,
        });
        let services = Arc::clone(services);
        Task::perform(
            async move { services.find_pauses(project, clips, pauses).await },
            move |result| Message::Found(pauses, result),
        )
    }

    pub(crate) fn found(&mut self, pauses: PausesDto, found: FoundPausesDto) {
        if let Some(proposal) = &mut self.proposal
            && proposal.pauses == pauses
        {
            proposal.found = Some(found);
        }
    }

    pub(crate) fn proposed_clips(&self) -> Vec<Uuid> {
        let proposal = self.proposal.as_ref();
        proposal.map_or_else(Vec::new, |proposal| proposal.clips.clone())
    }

    pub(crate) fn close(&mut self) -> bool {
        self.proposal.take().is_some()
    }

    pub(crate) fn accept(&mut self) -> Option<Removal> {
        let Proposal {
            clips,
            pauses,
            found,
        } = self.proposal.take()?;
        let revision = found?.revision;
        Some(Removal {
            revision,
            clips,
            pauses,
        })
    }

    pub(crate) fn view<'a>(&self, language: Language) -> Option<Element<'a, Message>> {
        let Proposal { pauses, found, .. } = self.proposal.as_ref()?;
        let toggle = |label, active, pauses| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(active))
                .on_press(Message::Toggled(pauses))
        };
        let some = found.as_ref().is_some_and(|found| !found.cuts.is_empty());
        let remove = language.pick("Quitar y cerrar huecos", "Remove and close the gaps");
        let bar = row![
            text(told(found.as_ref(), language)).size(13).width(Fill),
            toggle(
                language.pick("Muletillas", "Filler words"),
                pauses.fillers,
                PausesDto {
                    fillers: !pauses.fillers,
                    ..*pauses
                },
            ),
            toggle(
                language.pick("Silencios largos", "Long silences"),
                pauses.silences,
                PausesDto {
                    silences: !pauses.silences,
                    ..*pauses
                },
            ),
            button(text(remove).size(12))
                .style(style::chosen)
                .on_press_maybe(some.then_some(Message::Remove)),
            button(text("✕").size(12))
                .style(style::quiet)
                .on_press(Message::Closed),
        ];
        let bar = container(bar.spacing(8).align_y(Center));
        Some(
            bar.id(focus::DIALOG)
                .padding([4, 10])
                .style(style::notice)
                .into(),
        )
    }
}

fn told(found: Option<&FoundPausesDto>, language: Language) -> String {
    let Some(found) = found else {
        return language.pick("Buscando…", "Searching…").into();
    };
    if found.cuts.is_empty() {
        return language
            .pick(
                "No he encontrado nada que quitar en estos clips.",
                "Nothing to remove was found in these clips.",
            )
            .into();
    }
    let mut words: Vec<(&str, usize)> = Vec::new();
    for word in found.cuts.iter().flat_map(|cut| &cut.fillers) {
        match words.iter_mut().find(|(known, _)| known == word) {
            Some((_, times)) => *times += 1,
            None => words.push((word, 1)),
        }
    }
    let words: Vec<_> = words
        .iter()
        .map(|(word, times)| format!("{word} ×{times}"))
        .collect();
    let list = if words.is_empty() {
        String::new()
    } else {
        format!(" ({})", words.join(", "))
    };
    let tenths = found.duration_ticks() / (TICKS_PER_SECOND / 10);
    let (whole, part) = (tenths / 10, tenths % 10);
    let (fillers, silences) = (found.fillers(), found.silences());
    match language {
        Language::Spanish => format!(
            "Muletillas: {fillers}{list} · silencios largos: {silences} · se quitan {whole},{part} s"
        ),
        Language::English => format!(
            "Filler words: {fillers}{list} · long silences: {silences} · {whole}.{part} s removed"
        ),
    }
}
