use crate::inspector::shape_name;
use crate::meters::{self, Meters};
use crate::rhythm;
use crate::style::{self, Colors};
use crate::texts::Language;
use crate::{montage, nested};
use contracts::{
    ClipDto, ClipEdge, ClipKind, TICKS_PER_SECOND, TimelineDto, TrackDto, TrackType, TrimStyle,
};
use iced::keyboard::{self, Modifiers};
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Path, Stroke, Text};
use iced::widget::image::Handle;
use iced::{Color, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(crate) const HEADER: f32 = 132.0;
pub(crate) const RULER: f32 = 24.0;
pub(crate) const GAP: f32 = 2.0;
const EDGE: f32 = 7.0;
const SNAP: f32 = 9.0;
const BEAT_GAP: f32 = 6.0;
const PICTURE_ROOM: f32 = 60.0;
pub(crate) const SWITCH: f32 = 22.0;
pub(crate) const SWITCH_GAP: f32 = 2.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    Select,
    Blade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    Lock,
    Mute,
    Solo,
    Hide,
}

#[derive(Clone, Debug)]
pub(crate) enum Gesture {
    Scrub(i64),
    Choose(Vec<Uuid>),
    Cut {
        clip: Uuid,
        at: i64,
    },
    Move {
        clips: Vec<Uuid>,
        delta: i64,
        track: Option<Uuid>,
        insert: bool,
    },
    Trim {
        clip: Uuid,
        edge: ClipEdge,
        delta: i64,
        style: TrimStyle,
    },
    Slip {
        clip: Uuid,
        delta: i64,
    },
    Slide {
        clip: Uuid,
        delta: i64,
    },
    Zoom {
        factor: f32,
        around: f32,
    },
    Scroll(f32),
    Toggle(Uuid, Switch),
    Open(Uuid),
    Menu(Spot, Point),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Clip { clip: Uuid, at: i64 },
    Lane { track: Uuid, at: i64 },
    Header(Uuid),
    Ruler { marker: Option<Uuid>, at: i64 },
}

pub(crate) struct Scene<'a> {
    pub(crate) timeline: &'a TimelineDto,
    pub(crate) language: Language,
    pub(crate) names: &'a HashMap<Uuid, String>,
    pub(crate) waveforms: &'a HashMap<Uuid, Vec<u8>>,
    pub(crate) thumbnails: &'a HashMap<(Uuid, i64), Handle>,
    pub(crate) beats: &'a rhythm::Beats,
    pub(crate) selection: &'a HashSet<Uuid>,
    pub(crate) playhead: i64,
    pub(crate) zoom: f32,
    pub(crate) scroll: f32,
    pub(crate) tool: Tool,
    pub(crate) snapping: bool,
    pub(crate) marks: (Option<i64>, Option<i64>),
    pub(crate) cache: &'a Cache,
    pub(crate) meters: Option<&'a Meters>,
}

#[derive(Debug, Default)]
pub(crate) struct Pointer {
    drag: Option<Drag>,
    last: Option<Point>,
    modifiers: Modifiers,
    pressed: Option<(Uuid, Instant)>,
}

#[derive(Clone, Debug)]
enum Drag {
    Playhead,
    Clips {
        clips: Vec<Uuid>,
        primary: Uuid,
        from: Point,
        moved: bool,
    },
    Edge {
        clip: Uuid,
        edge: ClipEdge,
        from: f32,
    },
    Slip {
        clip: Uuid,
        from: f32,
    },
    Slide {
        clip: Uuid,
        from: f32,
    },
    Box {
        from: Point,
    },
}

#[expect(
    clippy::cast_precision_loss,
    reason = "screen positions need no more than f32 precision"
)]
pub(crate) fn seconds(ticks: i64) -> f32 {
    ticks as f32 / TICKS_PER_SECOND as f32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "timelines are far shorter than the i64 range"
)]
pub(crate) fn ticks(seconds: f32) -> i64 {
    (f64::from(seconds) * 705_600_000.0) as i64
}

pub(crate) fn row_height(kind: TrackType) -> f32 {
    match kind {
        TrackType::Video => 58.0,
        TrackType::Audio => 46.0,
        TrackType::Caption => 30.0,
    }
}

pub(crate) fn rows(timeline: &TimelineDto) -> Vec<(&TrackDto, f32)> {
    let of_kind = |kind| {
        timeline
            .tracks
            .iter()
            .filter(move |track| track.kind == kind)
    };
    let mut top = RULER;
    of_kind(TrackType::Caption)
        .chain(of_kind(TrackType::Video).rev())
        .chain(of_kind(TrackType::Audio))
        .map(|track| {
            let row = (track, top);
            top += row_height(track.kind) + GAP;
            row
        })
        .collect()
}

pub(crate) fn content_height(timeline: &TimelineDto) -> f32 {
    rows(timeline)
        .last()
        .map_or(RULER, |(track, top)| top + row_height(track.kind))
        + 8.0
}

fn end(clip: &ClipDto) -> i64 {
    clip.start_ticks + clip.duration_ticks
}

impl Scene<'_> {
    fn x(&self, ticks: i64) -> f32 {
        HEADER + (seconds(ticks) - self.scroll) * self.zoom
    }

    fn time_at(&self, x: f32) -> i64 {
        ticks(((x - HEADER) / self.zoom + self.scroll).max(0.0))
    }

    fn on_frame(&self, time: i64) -> i64 {
        let frame = self.timeline.frame_ticks.max(1);
        (time + frame / 2).div_euclid(frame) * frame
    }

    fn row_at(&self, y: f32) -> Option<&TrackDto> {
        rows(self.timeline)
            .into_iter()
            .find(|(track, top)| y >= *top && y < top + row_height(track.kind))
            .map(|(track, _)| track)
    }

    fn clip_at(&self, at: Point) -> Option<(&TrackDto, &ClipDto)> {
        let track = self.row_at(at.y)?;
        let clip = track
            .clips
            .iter()
            .find(|clip| at.x >= self.x(clip.start_ticks) && at.x < self.x(end(clip)))?;
        Some((track, clip))
    }

    fn clip(&self, id: Uuid) -> Option<(&TrackDto, &ClipDto)> {
        self.timeline.tracks.iter().find_map(|track| {
            let clip = track.clips.iter().find(|clip| clip.id == id)?;
            Some((track, clip))
        })
    }

    fn with_partners(&self, clips: &[Uuid]) -> HashSet<Uuid> {
        let links: HashSet<_> = clips
            .iter()
            .filter_map(|id| self.clip(*id)?.1.link_id)
            .collect();
        self.timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| {
                clips.contains(&clip.id) || clip.link_id.is_some_and(|link| links.contains(&link))
            })
            .map(|clip| clip.id)
            .collect()
    }

    fn snapped(&self, edges: &[i64], delta: i64, moving: &HashSet<Uuid>) -> i64 {
        let delta = self.on_frame(delta);
        if !self.snapping {
            return delta;
        }
        let targets = self
            .timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| !moving.contains(&clip.id))
            .flat_map(|clip| [clip.start_ticks, end(clip)])
            .chain(self.timeline.markers.iter().map(|marker| marker.at_ticks))
            .chain([0, self.playhead]);
        let beats = rhythm::beats_heard(self.beats, self.timeline)
            .filter(|(clip, _)| !moving.contains(&clip.id))
            .map(|(_, beat)| self.on_frame(beat));
        let targets = targets.chain(beats);
        let reach = ticks(SNAP / self.zoom);
        targets
            .flat_map(|target| edges.iter().map(move |edge| target - edge))
            .filter(|candidate| (candidate - delta).abs() <= reach)
            .min_by_key(|candidate| (candidate - delta).abs())
            .unwrap_or(delta)
    }

    fn move_delta(&self, clips: &[Uuid], from: Point, to: Point) -> i64 {
        let moving = self.with_partners(clips);
        let starts: Vec<_> = moving
            .iter()
            .filter_map(|id| self.clip(*id))
            .map(|(_, clip)| (clip.start_ticks, end(clip)))
            .collect();
        let edges: Vec<_> = starts
            .iter()
            .flat_map(|(start, end)| [*start, *end])
            .collect();
        let first = starts.iter().map(|(start, _)| *start).min().unwrap_or(0);
        let delta = ticks((to.x - from.x) / self.zoom);
        self.snapped(&edges, delta, &moving).max(-first)
    }

    fn trim_delta(&self, clip: Uuid, edge: ClipEdge, from: f32, to: f32) -> i64 {
        let Some((_, found)) = self.clip(clip) else {
            return 0;
        };
        let at = match edge {
            ClipEdge::Start => found.start_ticks,
            ClipEdge::End => end(found),
        };
        let moving = self.with_partners(&[clip]);
        let delta = self.snapped(&[at], ticks((to - from) / self.zoom), &moving);
        let shortest = self.timeline.frame_ticks;
        match edge {
            ClipEdge::Start => delta.min(found.duration_ticks - shortest),
            ClipEdge::End => delta.max(shortest - found.duration_ticks),
        }
    }

    fn target_track(&self, primary: Uuid, y: f32) -> Option<Uuid> {
        let (origin, _) = self.clip(primary)?;
        let target = self.row_at(y)?;
        (target.id != origin.id && target.kind == origin.kind && !target.locked)
            .then_some(target.id)
    }

    fn press(&self, pointer: &mut Pointer, at: Point) -> Option<Gesture> {
        if at.y < RULER {
            pointer.drag = Some(Drag::Playhead);
            return Some(Gesture::Scrub(self.on_frame(self.time_at(at.x))));
        }
        if at.x < HEADER {
            return self.switch_at(at);
        }
        let Some((track, clip)) = self.clip_at(at) else {
            pointer.drag = Some(Drag::Box { from: at });
            return (!pointer.modifiers.shift()).then(|| Gesture::Choose(Vec::new()));
        };
        if track.locked {
            return None;
        }
        let before = pointer.pressed.replace((clip.id, Instant::now()));
        let is_double = before.is_some_and(|(id, at)| id == clip.id && at.elapsed() < DOUBLE_CLICK);
        let is_plain = self.tool == Tool::Select && pointer.modifiers.is_empty();
        let is_nested = nested::sequence_of(clip).is_some();
        if is_nested && is_plain && is_double {
            pointer.pressed = None;
            return Some(Gesture::Open(clip.id));
        }
        if self.tool == Tool::Blade {
            return Some(Gesture::Cut {
                clip: clip.id,
                at: self.on_frame(self.time_at(at.x)),
            });
        }
        let (left, right) = (self.x(clip.start_ticks), self.x(end(clip)));
        let edge = EDGE.min((right - left) / 4.0);
        pointer.drag = Some(if at.x < left + edge {
            Drag::Edge {
                clip: clip.id,
                edge: ClipEdge::Start,
                from: at.x,
            }
        } else if at.x > right - edge {
            Drag::Edge {
                clip: clip.id,
                edge: ClipEdge::End,
                from: at.x,
            }
        } else if pointer.modifiers.alt() && pointer.modifiers.shift() {
            Drag::Slide {
                clip: clip.id,
                from: at.x,
            }
        } else if pointer.modifiers.alt() {
            Drag::Slip {
                clip: clip.id,
                from: at.x,
            }
        } else {
            let clips = if self.selection.contains(&clip.id) {
                self.selection.iter().copied().collect()
            } else {
                vec![clip.id]
            };
            Drag::Clips {
                clips,
                primary: clip.id,
                from: at,
                moved: false,
            }
        });
        let mut chosen = self.selection.clone();
        if pointer.modifiers.alt() {
            chosen = HashSet::from([clip.id]);
        } else if pointer.modifiers.shift() || pointer.modifiers.command() {
            if !chosen.insert(clip.id) {
                chosen.remove(&clip.id);
            }
        } else if !chosen.contains(&clip.id) {
            chosen = HashSet::from([clip.id]);
        }
        Some(Gesture::Choose(chosen.into_iter().collect()))
    }

    fn spot_at(&self, at: Point) -> Option<Spot> {
        let time = self.on_frame(self.time_at(at.x));
        if at.y < RULER {
            let marker = self
                .timeline
                .markers
                .iter()
                .find(|marker| (self.x(marker.at_ticks) - at.x).abs() <= EDGE)
                .map(|marker| marker.id);
            return (at.x >= HEADER).then_some(Spot::Ruler { marker, at: time });
        }
        let track = self.row_at(at.y)?;
        if at.x < HEADER || track.locked {
            return Some(Spot::Header(track.id));
        }
        Some(self.clip_at(at).map_or(
            Spot::Lane {
                track: track.id,
                at: time,
            },
            |(_, clip)| Spot::Clip {
                clip: clip.id,
                at: time,
            },
        ))
    }

    fn switch_at(&self, at: Point) -> Option<Gesture> {
        let track = self.row_at(at.y)?;
        let (position, _) = switches(track)
            .iter()
            .enumerate()
            .map(|(index, switch)| (index, switch_x(index), *switch))
            .find(|(_, x, _)| at.x >= *x && at.x < x + SWITCH)
            .map(|(index, _, switch)| (index, switch))?;
        Some(Gesture::Toggle(track.id, switches(track)[position]))
    }

    fn release(&self, pointer: &mut Pointer, at: Point) -> Option<Gesture> {
        match pointer.drag.take()? {
            Drag::Playhead => None,
            Drag::Clips {
                clips,
                primary,
                from,
                moved,
            } => {
                if !moved {
                    return None;
                }
                let delta = self.move_delta(&clips, from, at);
                let track = self.target_track(primary, at.y);
                let clips = if track.is_some() {
                    vec![primary]
                } else {
                    clips
                };
                (delta != 0 || track.is_some()).then_some(Gesture::Move {
                    clips,
                    delta,
                    track,
                    insert: pointer.modifiers.command(),
                })
            }
            Drag::Edge { clip, edge, from } => {
                let delta = self.trim_delta(clip, edge, from, at.x);
                let style = trim_style(pointer.modifiers);
                (delta != 0).then_some(Gesture::Trim {
                    clip,
                    edge,
                    delta,
                    style,
                })
            }
            Drag::Slip { clip, from } => {
                let delta = self.on_frame(ticks((from - at.x) / self.zoom));
                (delta != 0).then_some(Gesture::Slip { clip, delta })
            }
            Drag::Slide { clip, from } => {
                let delta = self.on_frame(ticks((at.x - from) / self.zoom));
                (delta != 0).then_some(Gesture::Slide { clip, delta })
            }
            Drag::Box { from } => {
                let area = area(from, at);
                let found = rows(self.timeline)
                    .into_iter()
                    .filter(|(track, top)| {
                        !track.locked
                            && *top < area.y + area.height
                            && top + row_height(track.kind) > area.y
                    })
                    .flat_map(|(track, _)| &track.clips)
                    .filter(|clip| {
                        self.x(clip.start_ticks) < area.x + area.width && self.x(end(clip)) > area.x
                    })
                    .map(|clip| clip.id);
                let mut chosen: HashSet<Uuid> = found.collect();
                if pointer.modifiers.shift() {
                    chosen.extend(self.selection);
                }
                (area.width > 3.0).then(|| Gesture::Choose(chosen.into_iter().collect()))
            }
        }
    }

    fn wheel(&self, pointer: &Pointer, delta: mouse::ScrollDelta, at: Point) -> Gesture {
        let (x, y) = match delta {
            mouse::ScrollDelta::Lines { x, y } => (x * 60.0, y * 60.0),
            mouse::ScrollDelta::Pixels { x, y } => (x, y),
        };
        if pointer.modifiers.command() || pointer.modifiers.alt() {
            return Gesture::Zoom {
                factor: 1.0015_f32.powf(y),
                around: at.x - HEADER,
            };
        }
        let amount = if x.abs() > y.abs() { x } else { y };
        Gesture::Scroll(self.scroll - amount / self.zoom)
    }

    pub(crate) fn shows_picture(&self, (asset, at): (Uuid, i64), width: f32) -> bool {
        let tracks = self.timeline.tracks.iter();
        let mut clips = tracks
            .filter(|track| track.kind != TrackType::Audio)
            .flat_map(|track| &track.clips);
        clips.any(|clip| {
            let (left, right) = (self.x(clip.start_ticks), self.x(end(clip)));
            let is_inside = right >= HEADER && left <= width;
            is_inside
                && right - left - 1.0 > PICTURE_ROOM
                && matches!(clip.kind, ClipKind::Asset { asset_id, source_start_ticks }
                    if (asset_id, source_start_ticks) == (asset, at))
        })
    }

    fn paint(&self, frame: &mut Frame, colors: &Colors) {
        let size = frame.size();
        frame.fill_rectangle(Point::ORIGIN, size, colors.background);
        self.paint_ruler(frame, size, colors);
        for (track, top) in rows(self.timeline) {
            let height = row_height(track.kind);
            frame.fill_rectangle(
                Point::new(HEADER, top),
                Size::new(size.width - HEADER, height),
                colors.lane,
            );
            for clip in &track.clips {
                self.paint_clip((frame, colors), track, clip, (0, top), 1.0);
            }
        }
        self.paint_marks(frame, size, colors);
        for marker in &self.timeline.markers {
            let x = self.x(marker.at_ticks);
            if x >= HEADER {
                frame.fill_rectangle(
                    Point::new(x - 3.0, RULER - 9.0),
                    Size::new(7.0, 9.0),
                    marker.tint.map_or(colors.good, montage::painted),
                );
                frame.fill_text(Text {
                    content: shortened(&marker.label, 120.0),
                    position: Point::new(x + 6.0, RULER - 13.0),
                    color: colors.text,
                    size: Pixels(10.0),
                    ..Text::default()
                });
            }
        }
        frame.fill_rectangle(Point::ORIGIN, Size::new(HEADER, size.height), colors.panel);
        for (track, top) in rows(self.timeline) {
            paint_header((frame, colors), track, top);
        }
    }

    fn paint_levels(&self, frame: &mut Frame, colors: &Colors, levels: &Meters) {
        let sounding = |track: &&TrackDto| track.kind == TrackType::Audio;
        let rows = rows(self.timeline).into_iter();
        for (track, top) in rows.filter(|(track, _)| sounding(track)) {
            let room = 2.0 * meters::BAR + 4.0;
            let area = Rectangle {
                x: 8.0,
                y: top + row_height(track.kind) - room,
                width: HEADER - 16.0,
                height: room,
            };
            meters::paint(frame, colors, area, levels.of(track.id));
        }
    }

    fn paint_marks(&self, frame: &mut Frame, size: Size, colors: &Colors) {
        let (start, end) = self.marks;
        if start.is_none() && end.is_none() {
            return;
        }
        let left = start.map_or(HEADER, |at| self.x(at)).max(HEADER);
        let right = end.map_or(size.width, |at| self.x(at)).min(size.width);
        if right > left {
            frame.fill_rectangle(
                Point::new(left, 0.0),
                Size::new(right - left, 4.0),
                colors.accent,
            );
        }
        for at in [start, end].into_iter().flatten() {
            let x = self.x(at);
            if x >= HEADER {
                frame.fill_rectangle(
                    Point::new(x - 1.0, 0.0),
                    Size::new(2.0, RULER),
                    colors.accent,
                );
            }
        }
    }

    fn paint_ruler(&self, frame: &mut Frame, size: Size, colors: &Colors) {
        let step = [0.1, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 300.0]
            .into_iter()
            .find(|step| step * self.zoom >= 64.0)
            .unwrap_or(600.0);
        let mut tick = (self.scroll / step).floor() * step;
        while (tick - self.scroll) * self.zoom < size.width {
            let x = HEADER + (tick - self.scroll) * self.zoom;
            frame.fill_rectangle(
                Point::new(x, RULER - 6.0),
                Size::new(1.0, 6.0),
                colors.muted,
            );
            frame.fill_text(Text {
                content: clock(ticks(tick)),
                position: Point::new(x + 4.0, 4.0),
                color: colors.muted,
                size: Pixels(11.0),
                ..Text::default()
            });
            tick += step;
        }
    }

    fn paint_clip(
        &self,
        (frame, colors): (&mut Frame, &Colors),
        track: &TrackDto,
        clip: &ClipDto,
        (shift, top): (i64, f32),
        opacity: f32,
    ) {
        let left = self.x(clip.start_ticks + shift);
        let right = self.x(end(clip) + shift);
        let limit = frame.width();
        if right < HEADER || left > limit {
            return;
        }
        let height = row_height(track.kind);
        let body = Rectangle {
            x: left,
            y: top + 1.0,
            width: (right - left - 1.0).max(1.0),
            height: height - 2.0,
        };
        let color = match (&clip.kind, track.kind) {
            (ClipKind::Title { .. } | ClipKind::Adjustment | ClipKind::Shape { .. }, _) => {
                colors.title
            }
            (ClipKind::Caption { .. }, _) => colors.caption,
            (ClipKind::Nested { .. }, TrackType::Video) => colors.accent,
            (_, TrackType::Audio) => colors.audio,
            _ => colors.video,
        };
        let color = clip.details.tint.map_or(color, montage::painted);
        let faded = if clip.disabled || track.hidden || track.muted {
            0.4
        } else {
            1.0
        } * opacity;
        let shape = Path::rounded_rectangle(body.position(), body.size(), 4.0.into());
        frame.fill(&shape, color.scale_alpha(faded));
        if let ClipKind::Asset {
            asset_id,
            source_start_ticks,
        } = &clip.kind
        {
            if track.kind == TrackType::Audio {
                self.paint_waveform(frame, clip, *asset_id, body);
                self.paint_beats(frame, track, clip, (shift, body), faded);
            } else if let Some(handle) = self.thumbnails.get(&(*asset_id, *source_start_ticks))
                && body.width > PICTURE_ROOM
            {
                let width = 46.0_f32.min(body.width);
                frame.draw_image(
                    Rectangle {
                        x: body.x + 1.0,
                        y: body.y + 17.0,
                        width,
                        height: body.height - 18.0,
                    },
                    canvas::Image::new(handle.clone()),
                );
            }
        }
        if body.width > 34.0 {
            let visible = body.x.max(HEADER);
            let room = (body.x + body.width - visible - 10.0).max(0.0);
            frame.fill_text(Text {
                content: shortened(&self.label(clip), room),
                position: Point::new(visible + 6.0, body.y + 3.0),
                color: Color::WHITE.scale_alpha(opacity),
                size: Pixels(11.0),
                ..Text::default()
            });
        }
        for keyframe in &clip.keyframes {
            let x = self.x(clip.start_ticks + shift + keyframe.at_ticks);
            if x < HEADER || x < body.x || x > body.x + body.width {
                continue;
            }
            let center = Point::new(x, body.y + body.height - 6.0);
            let mark = Path::new(|path| {
                path.move_to(Point::new(center.x, center.y - 4.0));
                path.line_to(Point::new(center.x + 4.0, center.y));
                path.line_to(Point::new(center.x, center.y + 4.0));
                path.line_to(Point::new(center.x - 4.0, center.y));
                path.close();
            });
            frame.fill(&mark, Color::WHITE.scale_alpha(faded));
        }
        if clip.transition.is_some() {
            let mark = Path::new(|path| {
                path.move_to(Point::new(body.x, body.y));
                path.line_to(Point::new(body.x + 12.0, body.y));
                path.line_to(Point::new(body.x, body.y + 12.0));
                path.close();
            });
            frame.fill(&mark, Color::WHITE.scale_alpha(0.7));
        }
        let selected = self.selection.contains(&clip.id);
        let (line, width) = if selected {
            (Color::from_rgb8(255, 206, 84), 2.0)
        } else {
            (Color::BLACK.scale_alpha(0.4), 1.0)
        };
        frame.stroke(&shape, Stroke::default().with_color(line).with_width(width));
    }

    fn paint_beats(
        &self,
        frame: &mut Frame,
        track: &TrackDto,
        clip: &ClipDto,
        (shift, body): (i64, Rectangle),
        opacity: f32,
    ) {
        let beats = rhythm::beats_in(self.beats, track, clip);
        let gap = beats
            .windows(2)
            .map(|pair| seconds(pair[1] - pair[0]))
            .next();
        let room = gap.unwrap_or(1.0) * self.zoom;
        let Some(step) = [1_u8, 4, 16]
            .into_iter()
            .find(|step| room * f32::from(*step) >= BEAT_GAP)
        else {
            return;
        };
        for beat in beats.into_iter().step_by(usize::from(step)) {
            let x = self.x(beat + shift);
            if x >= HEADER && x <= frame.width() {
                frame.fill_rectangle(
                    Point::new(x, body.y + body.height * 0.4),
                    Size::new(1.0, body.height * 0.6),
                    Color::from_rgb8(255, 206, 84).scale_alpha(0.7 * opacity),
                );
            }
        }
    }

    fn label(&self, clip: &ClipDto) -> String {
        let own = match &clip.kind {
            ClipKind::Asset { asset_id, .. } => {
                self.names.get(asset_id).cloned().unwrap_or_default()
            }
            ClipKind::Title { text } | ClipKind::Caption { text, .. } => text.replace('\n', " · "),
            ClipKind::Adjustment => "FX".into(),
            ClipKind::Shape { shape } => shape_name(shape.kind, self.language).into(),
            ClipKind::Nested { sequence, .. } => {
                nested::name(self.timeline, *sequence, self.language)
            }
        };
        let mut name = clip.details.name.clone().unwrap_or(own);
        let details = &clip.details;
        if details.still {
            name.push_str(self.language.pick(" · congelada", " · frozen"));
        } else if (clip.speed_percent - 100.0).abs() > 0.5 {
            name = format!("{name} · {:.0} %", clip.speed_percent);
        }
        if details.backward {
            name = format!("◀ {name}");
        }
        if !details.ramp.is_empty() {
            name.push_str(self.language.pick(" · variable", " · ramp"));
        }
        if details.group.is_some() {
            name = format!("⛓ {name}");
        }
        name
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "indexes are clamped to the visible part of the clip"
    )]
    fn paint_waveform(&self, frame: &mut Frame, clip: &ClipDto, asset: Uuid, body: Rectangle) {
        let Some(peaks) = self.waveforms.get(&asset) else {
            return;
        };
        let first = body.x.max(HEADER);
        let last = (body.x + body.width).min(frame.width());
        let bottom = body.y + body.height - 1.0;
        let room = body.height - 16.0;
        let shape = Path::new(|path| {
            let mut x = first;
            while x < last {
                let heard = |x: f32| {
                    let elapsed = ticks((x - body.x) / self.zoom);
                    let source = clip.source_at(elapsed).unwrap_or_default();
                    (seconds(source) * 50.0) as usize
                };
                let (near, far) = (heard(x), heard(x + 2.0));
                let (from, to) = (near.min(far), near.max(far));
                let peak = peaks
                    .get(from..=to.max(from))
                    .or_else(|| peaks.get(from..))
                    .and_then(|window| window.iter().max())
                    .copied()
                    .unwrap_or(0);
                let height = f32::from(peak) / 255.0 * room;
                path.rectangle(
                    Point::new(x, bottom - height),
                    Size::new(1.4, height.max(0.5)),
                );
                x += 2.0;
            }
        });
        frame.fill(&shape, Color::from_rgba8(180, 235, 210, 0.65));
    }

    fn paint_drag(&self, (frame, colors): (&mut Frame, &Colors), pointer: &Pointer, at: Point) {
        match &pointer.drag {
            Some(Drag::Clips {
                clips,
                primary,
                from,
                moved: true,
            }) => {
                let delta = self.move_delta(clips, *from, at);
                let target = self.target_track(*primary, at.y);
                let moving = self.with_partners(clips);
                for (track, top) in rows(self.timeline) {
                    for clip in track.clips.iter().filter(|clip| moving.contains(&clip.id)) {
                        let top = target
                            .filter(|_| clip.id == *primary)
                            .and_then(|id| {
                                rows(self.timeline)
                                    .into_iter()
                                    .find(|(row, _)| row.id == id)
                            })
                            .map_or(top, |(_, top)| top);
                        self.paint_clip((frame, colors), track, clip, (delta, top), 0.75);
                    }
                }
            }
            Some(Drag::Edge { clip, edge, from }) => {
                let delta = self.trim_delta(*clip, *edge, *from, at.x);
                for id in self.with_partners(&[*clip]) {
                    let Some((track, found)) = self.clip(id) else {
                        continue;
                    };
                    let mut preview = found.clone();
                    match edge {
                        ClipEdge::Start => {
                            preview.start_ticks += delta;
                            preview.duration_ticks -= delta;
                        }
                        ClipEdge::End => preview.duration_ticks += delta,
                    }
                    if let Some((_, top)) = rows(self.timeline)
                        .into_iter()
                        .find(|(row, _)| row.id == track.id)
                    {
                        self.paint_clip((frame, colors), track, &preview, (0, top), 0.85);
                    }
                }
            }
            Some(Drag::Slip { from, .. }) => frame.fill_text(Text {
                content: format!("{:+.2} s", (from - at.x) / self.zoom),
                position: Point::new(at.x + 12.0, at.y - 18.0),
                color: colors.text,
                size: Pixels(13.0),
                ..Text::default()
            }),
            Some(Drag::Slide { clip, from }) => {
                let delta = ticks((at.x - from) / self.zoom);
                for (track, top) in rows(self.timeline) {
                    for clip in track.clips.iter().filter(|found| found.id == *clip) {
                        self.paint_clip((frame, colors), track, clip, (delta, top), 0.75);
                    }
                }
            }
            Some(Drag::Box { from }) => {
                let area = area(*from, at);
                frame.fill_rectangle(area.position(), area.size(), colors.accent.scale_alpha(0.2));
            }
            _ => {}
        }
    }
}

fn trim_style(modifiers: Modifiers) -> TrimStyle {
    if modifiers.alt() {
        TrimStyle::Ripple
    } else if modifiers.command() {
        TrimStyle::Roll
    } else {
        TrimStyle::Normal
    }
}

fn area(from: Point, to: Point) -> Rectangle {
    Rectangle {
        x: from.x.min(to.x),
        y: from.y.min(to.y),
        width: (from.x - to.x).abs(),
        height: (from.y - to.y).abs(),
    }
}

fn shortened(text: &str, room: f32) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the room is a small positive number of pixels"
    )]
    let letters = (room / 6.0) as usize;
    if text.chars().count() <= letters {
        return text.into();
    }
    let kept: String = text.chars().take(letters.saturating_sub(1)).collect();
    if kept.is_empty() { kept } else { kept + "…" }
}

pub(crate) fn clock(at: i64) -> String {
    let hundredths = at / (TICKS_PER_SECOND / 100);
    format!(
        "{:02}:{:02}.{:02}",
        hundredths / 6000,
        hundredths / 100 % 60,
        hundredths % 100
    )
}

pub(crate) fn switches(track: &TrackDto) -> &'static [Switch] {
    match track.kind {
        TrackType::Audio => &[Switch::Mute, Switch::Solo, Switch::Lock],
        _ => &[Switch::Hide, Switch::Lock],
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "there are at most three switches"
)]
fn switch_x(index: usize) -> f32 {
    HEADER - (index as f32 + 1.0) * (SWITCH + SWITCH_GAP) - 4.0
}

fn paint_header((frame, colors): (&mut Frame, &Colors), track: &TrackDto, top: f32) {
    let height = row_height(track.kind);
    frame.fill_rectangle(
        Point::new(0.0, top + height),
        Size::new(HEADER, 1.0),
        colors.line,
    );
    frame.fill_text(Text {
        content: shortened(&track.name, 60.0),
        position: Point::new(8.0, top + height / 2.0 - 7.0),
        color: colors.text,
        size: Pixels(12.0),
        ..Text::default()
    });
    for (index, switch) in switches(track).iter().enumerate() {
        let (letter, active) = match switch {
            Switch::Lock => ("L", track.locked),
            Switch::Mute => ("M", track.muted),
            Switch::Solo => ("S", track.solo),
            Switch::Hide => ("H", track.hidden),
        };
        let at = Point::new(switch_x(index), top + height / 2.0 - 10.0);
        let shape = Path::rounded_rectangle(at, Size::new(SWITCH, 20.0), 4.0.into());
        frame.fill(&shape, if active { colors.accent } else { colors.raised });
        frame.fill_text(Text {
            content: letter.into(),
            position: Point::new(at.x + 7.0, at.y + 3.0),
            color: if active { Color::WHITE } else { colors.text },
            size: Pixels(11.0),
            ..Text::default()
        });
    }
}

impl canvas::Program<Gesture> for Scene<'_> {
    type State = Pointer;

    fn update(
        &self,
        pointer: &mut Pointer,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Gesture>> {
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            pointer.modifiers = *modifiers;
            return Some(Action::request_redraw());
        }
        let Event::Mouse(event) = event else {
            return None;
        };
        let inside = cursor.position_in(bounds);
        let dragged = cursor
            .position()
            .map(|position| Point::new(position.x - bounds.x, position.y - bounds.y))
            .or(pointer.last)
            .filter(|_| pointer.drag.is_some());
        let at = inside.or(dragged)?;
        pointer.last = Some(at);
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) if inside.is_some() => self
                .press(pointer, at)
                .map(|gesture| Action::publish(gesture).and_capture()),
            mouse::Event::ButtonPressed(mouse::Button::Right)
                if inside.is_some() && pointer.drag.is_none() =>
            {
                let position = cursor.position()?;
                self.spot_at(at)
                    .map(|spot| Action::publish(Gesture::Menu(spot, position)).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => Some(
                self.release(pointer, at)
                    .map_or_else(Action::request_redraw, Action::publish),
            ),
            mouse::Event::CursorMoved { .. } => match &mut pointer.drag {
                Some(Drag::Playhead) => {
                    let time = self.on_frame(self.time_at(at.x.max(HEADER)));
                    Some(Action::publish(Gesture::Scrub(time)))
                }
                Some(Drag::Clips { from, moved, .. }) => {
                    *moved |= (at.x - from.x).abs() > 4.0 || (at.y - from.y).abs() > 8.0;
                    Some(Action::request_redraw())
                }
                Some(_) => Some(Action::request_redraw()),
                None => None,
            },
            mouse::Event::WheelScrolled { delta } if inside.is_some() => {
                Some(Action::publish(self.wheel(pointer, *delta, at)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        pointer: &Pointer,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let colors = style::colors(theme);
        let clips = self
            .cache
            .draw(renderer, bounds.size(), |frame| self.paint(frame, colors));
        let mut overlay = Frame::new(renderer, bounds.size());
        if let Some(position) = cursor.position() {
            let at = Point::new(position.x - bounds.x, position.y - bounds.y);
            self.paint_drag((&mut overlay, colors), pointer, at);
        }
        if let Some(levels) = self.meters {
            self.paint_levels(&mut overlay, colors, levels);
        }
        let x = self.x(self.playhead);
        if x >= HEADER {
            overlay.fill_rectangle(
                Point::new(x - 0.5, 0.0),
                Size::new(1.5, bounds.height),
                colors.danger,
            );
            overlay.fill_rectangle(
                Point::new(x - 5.0, 0.0),
                Size::new(11.0, 8.0),
                colors.danger,
            );
        }
        vec![clips, overlay.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        pointer: &Pointer,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if matches!(pointer.drag, Some(Drag::Edge { .. })) {
            return mouse::Interaction::ResizingHorizontally;
        }
        let Some(at) = cursor
            .position_in(bounds)
            .filter(|at| at.x >= HEADER && at.y >= RULER)
        else {
            return mouse::Interaction::default();
        };
        let Some((_, clip)) = self.clip_at(at) else {
            return mouse::Interaction::default();
        };
        let (left, right) = (self.x(clip.start_ticks), self.x(end(clip)));
        let edge = EDGE.min((right - left) / 4.0);
        if self.tool == Tool::Blade {
            mouse::Interaction::Crosshair
        } else if at.x < left + edge || at.x > right - edge {
            mouse::Interaction::ResizingHorizontally
        } else if pointer.drag.is_some() {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::Grab
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{ColorDto, LookDto, TextStyleDto, VolumeDto};
    use iced::Fill;
    use iced_test::simulator;

    fn long_track(kind: TrackType, asset_id: Uuid) -> TrackDto {
        let second = contracts::TICKS_PER_SECOND;
        TrackDto {
            id: Uuid::now_v7(),
            kind,
            name: "V1".into(),
            locked: false,
            muted: false,
            solo: false,
            hidden: false,
            gain_db: 0.0,
            effects: contracts::SoundEffectsDto::default(),
            clips: (0..250)
                .map(|index| ClipDto {
                    id: Uuid::now_v7(),
                    start_ticks: index * second,
                    duration_ticks: second,
                    kind: ClipKind::Asset {
                        asset_id,
                        source_start_ticks: 0,
                    },
                    link_id: None,
                    disabled: false,
                    speed_percent: 100.0,
                    look: LookDto::default(),
                    color: ColorDto::default(),
                    volume: VolumeDto::default(),
                    transition: None,
                    lut: None,
                    mask: None,
                    keyframes: Vec::new(),
                    effects: Vec::new(),
                    blend: contracts::BlendDto::Normal,
                    details: contracts::ClipDetailsDto::default(),
                    color_steps: Vec::new(),
                    camera: contracts::CameraLogDto::None,
                    graphic: contracts::GraphicDto::default(),
                })
                .collect(),
        }
    }

    fn long_timeline(asset: Uuid) -> TimelineDto {
        TimelineDto {
            project_id: Uuid::now_v7(),
            revision: 1,
            width: 1080,
            height: 1920,
            frame_ticks: contracts::TICKS_PER_SECOND / 30,
            duration_ticks: 250 * contracts::TICKS_PER_SECOND,
            tracks: vec![
                long_track(TrackType::Video, asset),
                long_track(TrackType::Audio, asset),
            ],
            can_undo: false,
            can_redo: false,
            markers: Vec::new(),
            text_style: TextStyleDto::default(),
            is_branded: true,
            has_brand_clips: false,
            missing_font: None,
            nested: Vec::new(),
        }
    }

    #[test]
    fn dragging_with_modifiers_slips_or_slides_the_clip() {
        let timeline = long_timeline(Uuid::now_v7());
        let chosen = timeline.tracks[0].clips[2].id;
        let scene = Scene {
            timeline: &timeline,
            language: Language::Spanish,
            names: &HashMap::new(),
            waveforms: &HashMap::new(),
            thumbnails: &HashMap::new(),
            beats: &HashMap::new(),
            selection: &HashSet::new(),
            playhead: 0,
            marks: (None, None),
            zoom: 60.0,
            scroll: 0.0,
            tool: Tool::Select,
            snapping: true,
            cache: &Cache::default(),
            meters: None,
        };
        let from = Point::new(HEADER + 150.0, RULER + 20.0);
        let to = Point::new(from.x + 30.0, from.y);
        let drag = |modifiers| {
            let mut pointer = Pointer {
                modifiers,
                ..Pointer::default()
            };
            scene.press(&mut pointer, from);
            scene.release(&mut pointer, to)
        };
        let half = contracts::TICKS_PER_SECOND / 2;
        assert!(matches!(
            drag(Modifiers::ALT),
            Some(Gesture::Slip { clip, delta }) if clip == chosen && delta == -half
        ));
        assert!(matches!(
            drag(Modifiers::ALT | Modifiers::SHIFT),
            Some(Gesture::Slide { clip, delta }) if clip == chosen && delta == half
        ));
    }

    #[test]
    fn a_dragged_clip_sticks_to_the_beats_of_the_music_and_not_to_its_own() {
        let second = contracts::TICKS_PER_SECOND;
        let song = Uuid::now_v7();
        let mut timeline = long_timeline(song);
        for (track, start, length) in [(0, 0, second), (1, 10 * second, 5 * second)] {
            let clips = &mut timeline.tracks[track].clips;
            clips.truncate(1);
            clips[0].start_ticks = start;
            clips[0].duration_ticks = length;
        }
        let beats = HashMap::from([(song, vec![0, second * 7 / 10])]);
        let (names, waveforms, thumbnails) = (HashMap::new(), HashMap::new(), HashMap::new());
        let (selection, cache) = (HashSet::new(), Cache::default());
        let scene = |snapping| Scene {
            timeline: &timeline,
            language: Language::Spanish,
            names: &names,
            waveforms: &waveforms,
            thumbnails: &thumbnails,
            beats: &beats,
            selection: &selection,
            marks: (None, None),
            playhead: 0,
            zoom: 60.0,
            scroll: 0.0,
            tool: Tool::Select,
            snapping,
            cache: &cache,
            meters: None,
        };
        let picture = [timeline.tracks[0].clips[0].id];
        let near = Point::new(60.0 * 10.75, 0.0);
        let moved = |snapping| scene(snapping).move_delta(&picture, Point::ORIGIN, near);
        assert_eq!(moved(true), second * 107 / 10);
        assert!((moved(false) - second * 1075 / 100).abs() <= second / 30);
        let music = [timeline.tracks[1].clips[0].id];
        let alone = Point::new(60.0 * 0.7, 0.0);
        let own = scene(true).move_delta(&music, Point::ORIGIN, alone);
        assert_eq!(own, second * 7 / 10);
    }

    #[test]
    fn a_double_click_opens_a_nested_clip() {
        let timeline = crate::nested::tests::nested_timeline();
        let scene = Scene {
            timeline: &timeline,
            language: Language::Spanish,
            names: &HashMap::new(),
            waveforms: &HashMap::new(),
            thumbnails: &HashMap::new(),
            beats: &HashMap::new(),
            selection: &HashSet::new(),
            playhead: 0,
            marks: (None, None),
            zoom: 20.0,
            scroll: 0.0,
            tool: Tool::Select,
            snapping: true,
            cache: &Cache::default(),
            meters: None,
        };
        let holder = timeline.tracks[0].clips[0].id;
        let at = Point::new(HEADER + 240.0, RULER + 20.0);
        let mut pointer = Pointer::default();
        let first = scene.press(&mut pointer, at);
        assert!(matches!(first, Some(Gesture::Choose(_))));
        scene.release(&mut pointer, at);
        let second = scene.press(&mut pointer, at);
        assert!(matches!(second, Some(Gesture::Open(clip)) if clip == holder));
        assert!(pointer.drag.is_none());
    }

    #[test]
    #[ignore = "measures time; run it with --release --ignored --nocapture"]
    fn five_hundred_clips_are_drawn_within_a_frame_while_dragging() {
        let asset = Uuid::now_v7();
        let timeline = long_timeline(asset);
        let names = HashMap::from([(asset, "Entrevista.mp4".to_owned())]);
        let waveforms = HashMap::from([(asset, vec![120_u8; 60])]);
        for (view, zoom) in [("everything visible", 3.4), ("usual zoom", 60.0)] {
            let cache = Cache::default();
            let scene = Scene {
                timeline: &timeline,
                language: Language::Spanish,
                names: &names,
                waveforms: &waveforms,
                thumbnails: &HashMap::new(),
                beats: &HashMap::new(),
                selection: &HashSet::new(),
                playhead: 0,
                zoom,
                scroll: 0.0,
                tool: Tool::Select,
                snapping: true,
                marks: (None, None),
                cache: &cache,
                meters: None,
            };
            let canvas = canvas::Canvas::<_, Gesture>::new(scene)
                .width(Fill)
                .height(Fill);
            let mut screen = simulator(canvas);
            let mut at = Point::new(HEADER + 100.0, RULER + 20.0);
            screen.point_at(at);
            screen.simulate([Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))]);
            let mut taken: Vec<_> = (0..100)
                .map(|_| {
                    at.x += 5.0;
                    let started = Instant::now();
                    cache.clear();
                    screen.point_at(at);
                    screen.simulate([Event::Mouse(mouse::Event::CursorMoved { position: at })]);
                    screen.snapshot(&Theme::Dark).unwrap();
                    started.elapsed()
                })
                .collect();
            taken.sort();
            println!("{view}: median {:?}, p95 {:?}", taken[50], taken[95]);
        }
    }
}
