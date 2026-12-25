use crate::facade::catalog;
use crate::manual::add_track;
use crate::mapping::{edit, invalid};
use contracts::Result;
use domain::{
    Asset, Clip, ClipId, Content, EditCommand, FrameRate, LinkId, MediaKind, Placement, Speed,
    TimeCode, Timeline, Track, TrackId, TrackKind, TrackState,
};
use std::collections::HashSet;
use uuid::Uuid;

const MAX_CAMERAS: usize = 9;

pub(crate) fn cameras(recordings: &[Asset]) -> impl Iterator<Item = &Asset> {
    recordings.iter().filter(|asset| is_camera(asset))
}

fn is_camera(asset: &Asset) -> bool {
    asset.info.kind == MediaKind::Video
}

pub(crate) fn check(recordings: &[Asset]) -> Result<()> {
    let different: HashSet<_> = recordings.iter().map(|asset| asset.id).collect();
    let count = cameras(recordings).count();
    if different.len() < 2 || different.len() < recordings.len() || count == 0 {
        return Err(invalid("a multicam needs two recordings of the same scene"));
    }
    if count > MAX_CAMERAS {
        return Err(invalid("a multicam has nine cameras at most"));
    }
    if recordings.iter().any(|asset| !asset.info.has_audio) {
        return Err(invalid("every recording of a multicam needs sound"));
    }
    Ok(())
}

struct Take<'a> {
    asset: &'a Asset,
    zero: TimeCode,
    start: TimeCode,
    end: TimeCode,
}

impl Take<'_> {
    fn covers(&self, start: TimeCode, end: TimeCode) -> bool {
        self.start <= start && end <= self.end
    }

    fn clip(&self, start: TimeCode, end: TimeCode, link: LinkId, disabled: bool) -> Clip {
        let content = Content::Asset {
            asset_id: self.asset.id,
            source_start: start - self.zero,
            speed: Speed::NORMAL,
        };
        Clip {
            link: Some(link),
            disabled,
            ..Clip::new(ClipId::generate(), start, end - start, content)
        }
    }
}

fn next_frame(rate: FrameRate, at: TimeCode) -> TimeCode {
    let start = rate.frame_start(at);
    if start < at {
        rate.time_of_frame(rate.nearest_frame(start) + 1)
    } else {
        start
    }
}

fn takes<'a>(
    timeline: &Timeline,
    recordings: &'a [Asset],
    offsets: &[TimeCode],
) -> Result<Vec<Take<'a>>> {
    let rate = timeline.canvas().frame_rate;
    let base = next_frame(rate, timeline.duration());
    let first = offsets.iter().min().copied().unwrap_or_default();
    recordings
        .iter()
        .zip(offsets)
        .map(|(asset, offset)| {
            let unusable = || invalid(format!("the length of {} is unknown", asset.path.display()));
            let zero = base + *offset - first;
            let length = asset.info.duration.ok_or_else(unusable)?;
            Ok(Take {
                asset,
                zero,
                start: next_frame(rate, zero),
                end: rate.frame_start(zero + length),
            })
        })
        .collect()
}

struct Lanes {
    pictures: Vec<TrackId>,
    main: TrackId,
    muted: Vec<TrackId>,
    added: Vec<EditCommand>,
}

fn lanes(timeline: &Timeline, takes: &[Take<'_>]) -> Lanes {
    let mut added = Vec::new();
    let muted = TrackState {
        muted: true,
        ..TrackState::default()
    };
    let known = |kind, wanted: fn(&TrackState) -> bool| {
        timeline
            .tracks()
            .iter()
            .filter(move |track| track.kind == kind && !track.state.locked && wanted(&track.state))
            .map(|track| track.id)
    };
    let mut create = |kind, name: &str, state: TrackState| {
        let id = TrackId::generate();
        added.push(add_track(id, kind, name));
        if state != TrackState::default() {
            added.push(EditCommand::SetTrackState { id, state });
        }
        id
    };
    let cameras = takes.iter().filter(|take| is_camera(take.asset)).count();
    let mut pictures: Vec<_> = known(TrackKind::Video, |state| !state.hidden)
        .take(cameras)
        .collect();
    for number in pictures.len() + 1..=cameras {
        let name = format!("Cámara {number}");
        pictures.push(create(TrackKind::Video, &name, TrackState::default()));
    }
    let main = known(TrackKind::Audio, |state| !state.muted)
        .next()
        .unwrap_or_else(|| create(TrackKind::Audio, "A", TrackState::default()));
    let mut quiet: Vec<_> = known(TrackKind::Audio, |state| state.muted)
        .take(takes.len() - 1)
        .collect();
    while quiet.len() + 1 < takes.len() {
        quiet.push(create(TrackKind::Audio, "A", muted));
    }
    Lanes {
        pictures,
        main,
        muted: quiet,
        added,
    }
}

pub(crate) fn create(
    timeline: &Timeline,
    recordings: &[Asset],
    offsets: &[TimeCode],
) -> Result<Vec<EditCommand>> {
    let mut takes = takes(timeline, recordings, offsets)?;
    takes.sort_by_key(|take| is_camera(take.asset));
    let lanes = lanes(timeline, &takes);
    let mut cuts: Vec<_> = takes
        .iter()
        .flat_map(|take| [take.start, take.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut clips = Vec::new();
    for cut in cuts.windows(2) {
        let (start, end) = (cut[0], cut[1]);
        let link = LinkId::generate();
        let recording = || {
            let numbered = takes.iter().enumerate();
            numbered.filter(|(_, take)| take.covers(start, end))
        };
        let heard = recording().next().map(|(index, _)| index);
        for (index, take) in recording() {
            let own = index.checked_sub(1).filter(|_| heard != Some(index));
            let track = own.map_or(lanes.main, |own| lanes.muted[own]);
            clips.push((track, take.clip(start, end, link, false)));
        }
        let pictures = takes.iter().filter(|take| is_camera(take.asset));
        let mut hidden = false;
        for (track, take) in lanes.pictures.iter().zip(pictures) {
            if take.covers(start, end) {
                clips.push((*track, take.clip(start, end, link, hidden)));
                hidden = true;
            }
        }
    }
    let mut commands = lanes.added;
    commands.push(EditCommand::AddClips {
        clips,
        placement: Placement::Strict,
    });
    Ok(commands)
}

fn angles_with<'a>(
    timeline: &'a Timeline,
    clip: &Clip,
) -> impl Iterator<Item = (&'a Track, &'a Clip)> {
    let link = clip.link;
    timeline.clips().filter(move |(track, other)| {
        link.is_some() && track.kind == TrackKind::Video && other.link == link
    })
}

fn shown(timeline: &Timeline, clip: &Clip) -> Option<TrackId> {
    angles_with(timeline, clip)
        .filter(|(_, angle)| !angle.disabled)
        .last()
        .map(|(track, _)| track.id)
}

pub(crate) fn is_covered(timeline: &Timeline, clip: &Clip) -> bool {
    shown(timeline, clip).is_some()
}

pub(crate) fn switch(
    timeline: &Timeline,
    assets: &[Asset],
    track: Uuid,
    at: TimeCode,
) -> Result<Vec<EditCommand>> {
    let track = TrackId::from_uuid(track);
    let chosen = timeline
        .track(track)
        .and_then(|track| track.clip_at(at))
        .filter(|clip| angles_with(timeline, clip).count() > 1)
        .ok_or_else(|| invalid("this camera was not recording at this moment"))?;
    let before = shown(timeline, chosen);
    let mut enabled = angles_with(timeline, chosen).filter(|(_, angle)| !angle.disabled);
    if before == Some(track) && enabled.nth(1).is_none() {
        return Ok(Vec::new());
    }
    let mut commands = Vec::new();
    let mut from = timeline.canvas().frame_rate.frame_start(at);
    if from > chosen.start {
        commands.push(EditCommand::Split {
            clip: chosen.id,
            at: from,
        });
    } else {
        from = chosen.start;
    }
    let draft =
        domain::apply(timeline, &commands, &catalog(assets)).map_err(|error| edit(&error))?;
    let following = draft
        .track(track)
        .into_iter()
        .flat_map(|track| &track.clips);
    let first = from;
    for clip in following.skip_while(|clip| clip.start < first) {
        if clip.start != from || shown(&draft, clip) != before {
            break;
        }
        let others = angles_with(&draft, clip).map(|(_, angle)| angle.id);
        commands.push(EditCommand::SetDisabled {
            clips: others.filter(|id| *id != clip.id).collect(),
            disabled: true,
        });
        commands.push(EditCommand::SetDisabled {
            clips: vec![clip.id],
            disabled: false,
        });
        from = clip.end();
    }
    Ok(commands)
}
