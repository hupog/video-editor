use crate::focus::control;
use crate::timeline::{
    Gesture, HEADER, RULER, SWITCH, SWITCH_GAP, Spot, row_height, rows, seconds, switches,
};
use contracts::{ClipDto, TimelineDto, TrackDto, TrackType};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Column, Id, Row, container, space, stack};
use iced::{Element, Fill, Padding, Point, Rectangle};
use std::collections::HashSet;
use uuid::Uuid;

pub(crate) const SCROLL: Id = Id::new("timeline-lanes");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Here,
    Previous,
    Next,
    Above,
    Below,
}

const fn end(clip: &ClipDto) -> i64 {
    clip.start_ticks + clip.duration_ticks
}

const fn contains(clip: &ClipDto, at: i64) -> bool {
    clip.start_ticks <= at && at < end(clip)
}

const fn away(clip: &ClipDto, at: i64) -> i64 {
    if contains(clip, at) {
        0
    } else if at < clip.start_ticks {
        clip.start_ticks - at
    } else {
        at - end(clip) + 1
    }
}

fn nearest(track: &TrackDto, at: i64) -> Option<&ClipDto> {
    track.clips.iter().min_by_key(|clip| away(clip, at))
}

fn usable(timeline: &TimelineDto) -> Vec<&TrackDto> {
    rows(timeline)
        .into_iter()
        .map(|(track, _)| track)
        .filter(|track| !track.locked && !track.clips.is_empty())
        .collect()
}

fn here<'a>(tracks: &[&'a TrackDto], chosen: Option<Uuid>, at: i64) -> Option<&'a ClipDto> {
    let mut found: Vec<_> = tracks
        .iter()
        .filter_map(|track| Some((track.kind, nearest(track, at)?)))
        .collect();
    found.sort_by_key(|(kind, clip)| (away(clip, at), *kind != TrackType::Video));
    let under: Vec<_> = found
        .iter()
        .filter(|(_, clip)| contains(clip, at))
        .collect();
    let current = under
        .iter()
        .position(|(_, clip)| Some(clip.id) == chosen)
        .map_or(0, |index| (index + 1) % under.len());
    under
        .get(current)
        .copied()
        .or_else(|| found.first())
        .map(|(_, clip)| *clip)
}

pub(crate) fn step(
    timeline: &TimelineDto,
    selection: &HashSet<Uuid>,
    playhead: i64,
    step: Step,
) -> Option<Uuid> {
    let tracks = usable(timeline);
    let current = tracks.iter().enumerate().find_map(|(index, track)| {
        let chosen = track
            .clips
            .iter()
            .filter(|clip| selection.contains(&clip.id));
        Some((index, chosen.min_by_key(|clip| clip.start_ticks)?))
    });
    let clip = match (step, current) {
        (Step::Here, _) | (_, None) => here(&tracks, current.map(|(_, clip)| clip.id), playhead),
        (Step::Previous, Some((index, current))) => tracks[index]
            .clips
            .iter()
            .filter(|clip| clip.start_ticks < current.start_ticks)
            .max_by_key(|clip| clip.start_ticks),
        (Step::Next, Some((index, current))) => tracks[index]
            .clips
            .iter()
            .filter(|clip| clip.start_ticks > current.start_ticks)
            .min_by_key(|clip| clip.start_ticks),
        (Step::Above, Some((index, current))) => index
            .checked_sub(1)
            .and_then(|above| nearest(tracks[above], current.start_ticks)),
        (Step::Below, Some((index, current))) => tracks
            .get(index + 1)
            .and_then(|below| nearest(below, current.start_ticks)),
    };
    clip.map(|clip| clip.id)
}

pub(crate) fn place(timeline: &TimelineDto, id: Uuid) -> Option<(f32, &TrackDto, &ClipDto)> {
    rows(timeline).into_iter().find_map(|(track, top)| {
        let clip = track.clips.iter().find(|clip| clip.id == id)?;
        Some((top, track, clip))
    })
}

pub(crate) struct View {
    pub(crate) area: Rectangle,
    pub(crate) zoom: f32,
    pub(crate) scroll: f32,
    pub(crate) offset: f32,
}

pub(crate) fn menu(
    timeline: &TimelineDto,
    selection: &HashSet<Uuid>,
    playhead: i64,
    view: &View,
) -> (Spot, Point) {
    let chosen = selection
        .iter()
        .filter_map(|id| place(timeline, *id))
        .min_by_key(|(_, _, clip)| (away(clip, playhead), clip.start_ticks));
    let (spot, at, middle) = match chosen {
        Some((top, track, clip)) => {
            let at = if contains(clip, playhead) {
                playhead
            } else {
                clip.start_ticks
            };
            let middle = top + row_height(track.kind) / 2.0;
            (Spot::Clip { clip: clip.id, at }, at, middle)
        }
        None => empty_spot(timeline, playhead),
    };
    let area = view.area;
    let x = area.x + HEADER + (seconds(at) - view.scroll) * view.zoom;
    let y = area.y + middle;
    let top = area.y + view.offset;
    let shown = Point::new(
        x.clamp(area.x + HEADER, (area.x + area.width).max(area.x + HEADER)),
        y.clamp(top, top + area.height),
    );
    (spot, shown)
}

fn empty_spot(timeline: &TimelineDto, at: i64) -> (Spot, i64, f32) {
    let marker = timeline
        .markers
        .iter()
        .find(|marker| (marker.at_ticks - at).abs() * 2 < timeline.frame_ticks)
        .map(|marker| marker.id);
    let lane = rows(timeline)
        .into_iter()
        .filter(|(track, _)| !track.locked && marker.is_none())
        .min_by_key(|(track, _)| track.kind != TrackType::Video);
    match lane {
        Some((track, top)) => (
            Spot::Lane {
                track: track.id,
                at,
            },
            at,
            top + row_height(track.kind) / 2.0,
        ),
        None => (Spot::Ruler { marker, at }, at, RULER / 2.0),
    }
}

pub(crate) fn with_switches<'a>(
    canvas: impl Into<Element<'a, Gesture>>,
    timeline: &TimelineDto,
) -> Element<'a, Gesture> {
    let mut headers = Column::new().push(space().height(RULER)).width(HEADER);
    for (track, top) in rows(timeline) {
        let id = track.id;
        let buttons =
            switches(track)
                .iter()
                .rev()
                .fold(Row::new().spacing(SWITCH_GAP), |row, switch| {
                    let shape = space().width(SWITCH).height(20);
                    row.push(
                        control(shape)
                            .press(Some(Gesture::Toggle(id, *switch)))
                            .menu(move |bounds| Gesture::Menu(Spot::Header(id), bounds.center())),
                    )
                });
        let next = top + row_height(track.kind);
        headers = headers
            .push(
                container(buttons)
                    .width(Fill)
                    .height(next - top)
                    .padding(Padding::default().right(4.0 + SWITCH_GAP))
                    .align_x(Horizontal::Right)
                    .align_y(Vertical::Center),
            )
            .push(space().height(crate::timeline::GAP));
    }
    stack![canvas.into(), headers].into()
}

#[cfg(test)]
mod tests;
