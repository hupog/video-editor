use super::montage::{Cut, Medium, Montage, Shown};
use super::{Losses, shortened};
use crate::manual::add_track;
use contracts::LossKindDto;
use domain::{
    Animated, Asset, Canvas, Clip, ClipId, Content, EditCommand, Fit, LinkId, Marker, MarkerId,
    Placement, StyleId, TimeCode, TimeRange, Timeline, Title, TrackId, TrackKind, Transform,
};

const HOUR: TimeCode = TimeCode::from_millis(3_600_000);
const MOST_TRACKS: usize = 100;
const TOLERANCE: TimeCode = TimeCode::from_millis(50);

#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub(crate) asset: Asset,
    pub(crate) is_missing: bool,
}

pub(crate) struct Placed {
    pub(crate) commands: Vec<EditCommand>,
    pub(crate) losses: Losses,
    pub(crate) clips: usize,
}

struct Row {
    track: TrackId,
    busy: Vec<TimeRange>,
}

struct Placing<'a> {
    timeline: &'a Timeline,
    commands: Vec<EditCommand>,
    clips: Vec<(TrackId, Clip)>,
    pictures: Vec<Row>,
    sounds: Vec<Row>,
    losses: Losses,
}

fn source_end(cut: &Cut) -> TimeCode {
    cut.source_start + cut.speed.timeline_to_source(cut.duration)
}

pub(crate) fn used_until(montage: &Montage, medium: usize) -> TimeCode {
    let cuts = cuts_of(montage, medium);
    cuts.map(source_end).max().unwrap_or_default()
}

fn cuts_of(montage: &Montage, medium: usize) -> impl Iterator<Item = &Cut> {
    let cuts = montage.lanes.iter().flat_map(|lane| &lane.cuts);
    cuts.filter(move |cut| cut.shown == Shown::Medium(medium))
}

fn timecode_origin(montage: &Montage, medium: usize, duration: Option<TimeCode>) -> TimeCode {
    let first = cuts_of(montage, medium).map(|cut| cut.source_start).min();
    let first = first.unwrap_or_default();
    let last = used_until(montage, medium);
    let hours = TimeCode::from_ticks(first.ticks() / HOUR.ticks() * HOUR.ticks());
    match duration {
        Some(length) if last > length + TOLERANCE && last - hours <= length + TOLERANCE => hours,
        _ => TimeCode::ZERO,
    }
}

impl Placing<'_> {
    fn track(&mut self, kind: TrackKind, wanted: usize, range: TimeRange) -> Option<TrackId> {
        let rows = match kind {
            TrackKind::Audio => &mut self.sounds,
            TrackKind::Video | TrackKind::Caption => &mut self.pictures,
        };
        let is_free = |row: &Row| !row.busy.iter().any(|busy| busy.overlaps(&range));
        let later = rows.iter().skip(wanted).position(is_free);
        let found = later.map_or(rows.len().max(wanted), |later| wanted + later);
        if found >= MOST_TRACKS {
            self.losses.add(LossKindDto::Tracks);
            return None;
        }
        if found != wanted {
            self.losses.add(LossKindDto::Overlaps);
        }
        while rows.len() <= found {
            let own = self.timeline.tracks().iter();
            let mut own = own.filter(|track| track.kind == kind && !track.state.locked);
            let track = own.nth(rows.len()).map(|track| track.id);
            let track = track.unwrap_or_else(|| {
                let id = TrackId::generate();
                let letter = if kind == TrackKind::Audio { "A" } else { "V" };
                let name = format!("{letter}{}", rows.len() + 1);
                self.commands.push(add_track(id, kind, &name));
                id
            });
            rows.push(Row {
                track,
                busy: Vec::new(),
            });
        }
        rows[found].busy.push(range);
        Some(rows[found].track)
    }

    fn place(
        &mut self,
        cut: &Cut,
        content: &Content,
        (seen, heard): (bool, bool),
        (picture, sound): (usize, usize),
    ) {
        let Ok(range) = TimeRange::new(cut.start, cut.end()) else {
            return;
        };
        let link = (seen && heard).then(LinkId::generate);
        for (kind, row) in [
            seen.then_some((TrackKind::Video, picture)),
            heard.then_some((TrackKind::Audio, sound)),
        ]
        .into_iter()
        .flatten()
        {
            let Some(track) = self.track(kind, row, range) else {
                continue;
            };
            let mut clip = Clip::new(ClipId::generate(), cut.start, cut.duration, content.clone());
            clip.link = link;
            clip.disabled = !cut.enabled;
            if kind == TrackKind::Audio {
                clip.sound.gain_db = Animated::Fixed(cut.gain_db);
            } else if !cut.fills {
                clip.transform = Transform {
                    fit: Fit::Contain,
                    ..Transform::default()
                };
            }
            self.clips.push((track, clip));
        }
    }

    fn medium(&mut self, cut: &Cut, found: &Found, origin: TimeCode, rows: (usize, usize)) {
        let facts = found.asset.facts();
        let (seen, heard) = (
            cut.has_picture && facts.has_video,
            cut.has_sound && facts.has_audio,
        );
        if cut.has_picture && !seen {
            self.losses.add(LossKindDto::NoPicture);
        }
        if cut.has_sound && !heard {
            self.losses.add(LossKindDto::NoSound);
        }
        let mut kept = cut.clone();
        kept.source_start = kept.source_start - origin;
        if let Some(length) = facts.duration {
            let start = kept.source_start.max(TimeCode::ZERO);
            let is_early = kept.source_start < -TOLERANCE;
            kept.source_start = start;
            let left = kept.speed.source_to_timeline(length - start);
            if left < kept.duration {
                let is_cut_short = kept.duration - left > TOLERANCE;
                kept.duration = left;
                if is_cut_short || is_early {
                    self.losses.add(LossKindDto::OutsideMedia);
                }
            } else if is_early {
                self.losses.add(LossKindDto::OutsideMedia);
            }
        } else {
            kept.source_start = TimeCode::ZERO;
        }
        if kept.duration <= TimeCode::ZERO {
            return;
        }
        let content = Content::Asset {
            asset_id: found.asset.id,
            source_start: kept.source_start,
            speed: kept.speed,
        };
        self.place(&kept, &content, (seen, heard), rows);
    }
}

fn canvas(montage: &Montage, current: Canvas) -> Canvas {
    let even = |side: u32| side.clamp(2, 8192) / 2 * 2;
    let size = montage
        .size
        .map(|(width, height)| (even(width), even(height)));
    let (width, height) = size.unwrap_or((current.width, current.height));
    Canvas {
        frame_rate: montage.rate.unwrap_or(current.frame_rate),
        ..current.with_size(width, height)
    }
}

pub(crate) fn placed(montage: &Montage, timeline: &Timeline, found: &[Found]) -> Placed {
    let base = timeline.duration();
    let mut placing = Placing {
        timeline,
        commands: Vec::new(),
        clips: Vec::new(),
        pictures: Vec::new(),
        sounds: Vec::new(),
        losses: montage.losses.clone(),
    };
    let current = *timeline.canvas();
    if base == TimeCode::ZERO {
        let canvas = canvas(montage, current);
        if canvas != current {
            placing.commands.push(EditCommand::SetCanvas { canvas });
        }
    } else if montage.rate.is_some_and(|rate| rate != current.frame_rate) {
        placing.losses.add(LossKindDto::FrameRate);
    }
    let missing = found.iter().filter(|found| found.is_missing).count();
    placing.losses.add_many(LossKindDto::MissingMedia, missing);
    let media: &[Medium] = &montage.media;
    let origins: Vec<_> = (0..media.len())
        .zip(found)
        .map(|(medium, found)| timecode_origin(montage, medium, found.asset.info.duration))
        .collect();
    let moved = origins.iter().filter(|origin| **origin > TimeCode::ZERO);
    let moved = moved.count();
    placing.losses.add_many(LossKindDto::MovedByTimecode, moved);
    let is_seen = |lane: &&super::montage::Lane| lane.cuts.iter().any(|cut| cut.has_picture);
    let mut order: Vec<_> = montage.lanes.iter().filter(is_seen).collect();
    order.sort_by_key(|lane| lane.number);
    let seen = order.len();
    order.extend(montage.lanes.iter().filter(|lane| !is_seen(lane)));
    let mut heard: Vec<_> = order
        .iter()
        .filter(|lane| lane.cuts.iter().any(|cut| cut.has_sound))
        .map(|lane| lane.number)
        .collect();
    heard.sort_by_key(|number| (*number != 0, number.abs()));
    for (lane, position) in order.iter().zip(0_usize..) {
        let sound = heard.iter().position(|number| *number == lane.number);
        let rows = (position.min(seen), sound.unwrap_or(0));
        for cut in &lane.cuts {
            let mut cut = cut.clone();
            cut.start += base;
            match &cut.shown {
                Shown::Medium(medium) => {
                    if let (Some(found), Some(origin)) = (found.get(*medium), origins.get(*medium))
                    {
                        placing.medium(&cut, found, *origin, rows);
                    }
                }
                Shown::Title(text) => {
                    let title = Title {
                        text: text.clone(),
                        style: StyleId::new("title"),
                    };
                    let content = Content::Title { title };
                    placing.place(&cut, &content, (true, false), rows);
                }
            }
        }
    }
    for (at, label) in &montage.markers {
        let marker = Marker {
            id: MarkerId::generate(),
            at: base + *at,
            label: shortened(label, super::LONGEST_NAME),
            note: String::new(),
            tint: None,
        };
        placing.commands.push(EditCommand::AddMarker { marker });
    }
    let clips = placing.clips.len();
    let mut commands = placing.commands;
    if clips > 0 {
        commands.push(EditCommand::AddClips {
            clips: placing.clips,
            placement: Placement::Strict,
        });
    }
    Placed {
        commands,
        losses: placing.losses,
        clips,
    }
}
