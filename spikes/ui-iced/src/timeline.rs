use crate::metrics::Metrics;
use iced::widget::canvas::{self, Cache, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse};
use std::sync::Arc;
use std::time::Instant;

const TRACKS: usize = 6;
const TRACK_HEIGHT: f32 = 44.0;
const RULER_HEIGHT: f32 = 22.0;

struct Clip {
    track: usize,
    start: f32,
    length: f32,
    label: String,
}

pub struct Timeline {
    clips: Vec<Clip>,
    pub total_seconds: f32,
    pub scroll_seconds: f32,
    pub pixels_per_second: f32,
    pub playhead: f32,
    cache: Cache,
    metrics: Arc<Metrics>,
}

impl Timeline {
    pub fn new(count: usize, metrics: Arc<Metrics>) -> Self {
        let mut ends = [0.0_f32; TRACKS];
        let clips = (0..count)
            .map(|index| {
                let track = index % TRACKS;
                let length = 1.0 + ((index * 37) % 50) as f32 / 10.0;
                let start = ends[track] + ((index * 13) % 5) as f32 / 10.0;
                ends[track] = start + length;
                Clip {
                    track,
                    start,
                    length,
                    label: format!("Clip {index} · acción"),
                }
            })
            .collect();
        Self {
            clips,
            total_seconds: ends.into_iter().fold(0.0, f32::max),
            scroll_seconds: 0.0,
            pixels_per_second: 40.0,
            playhead: 0.0,
            cache: Cache::new(),
            metrics,
        }
    }

    pub fn drag(&mut self, index: usize, wanted: f32) {
        let threshold = 8.0 / self.pixels_per_second;
        let length = self.clips[index].length;
        let mut best = (threshold, wanted);
        for (other, clip) in self.clips.iter().enumerate() {
            if other == index {
                continue;
            }
            for edge in [clip.start, clip.start + clip.length] {
                for candidate in [edge, edge - length] {
                    let distance = (candidate - wanted).abs();
                    if distance < best.0 {
                        best = (distance, candidate);
                    }
                }
            }
        }
        self.clips[index].start = best.1.max(0.0);
    }

    pub fn moved(&self) {
        self.cache.clear();
    }

    fn paint(&self, frame: &mut Frame) {
        let size = frame.size();
        frame.fill_rectangle(Point::ORIGIN, size, Color::from_rgb8(24, 25, 29));
        let step = if self.pixels_per_second > 30.0 {
            1.0
        } else {
            10.0
        };
        let mut tick = (self.scroll_seconds / step).floor() * step;
        while (tick - self.scroll_seconds) * self.pixels_per_second < size.width {
            let x = (tick - self.scroll_seconds) * self.pixels_per_second;
            frame.fill_rectangle(
                Point::new(x, RULER_HEIGHT - 6.0),
                Size::new(1.0, 6.0),
                Color::from_rgb8(120, 120, 130),
            );
            frame.fill_text(Text {
                content: format!("{tick:.0}s"),
                position: Point::new(x + 3.0, 3.0),
                color: Color::from_rgb8(150, 150, 160),
                size: Pixels(11.0),
                ..Text::default()
            });
            tick += step;
        }
        for clip in &self.clips {
            self.paint_clip(frame, clip, size);
        }
    }

    fn paint_clip(&self, frame: &mut Frame, clip: &Clip, size: Size) {
        let x = (clip.start - self.scroll_seconds) * self.pixels_per_second;
        let width = clip.length * self.pixels_per_second - 1.0;
        if x + width < 0.0 || x > size.width {
            return;
        }
        let y = RULER_HEIGHT + clip.track as f32 * TRACK_HEIGHT + 2.0;
        let height = TRACK_HEIGHT - 4.0;
        let body = Path::rounded_rectangle(
            Point::new(x, y),
            Size::new(width.max(1.0), height),
            4.0.into(),
        );
        let hue = 0.25 + 0.1 * clip.track as f32;
        frame.fill(&body, Color::from_rgb(0.2, hue * 0.8, hue));
        frame.stroke(
            &body,
            Stroke::default().with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.25)),
        );
        let bars = (width / 4.0) as usize;
        for bar in 0..bars.min(200) {
            let level = 4.0 + ((bar * 7 + clip.track * 3) % 11) as f32;
            frame.fill_rectangle(
                Point::new(x + bar as f32 * 4.0 + 1.0, y + height - level - 2.0),
                Size::new(2.0, level),
                Color::from_rgba(1.0, 1.0, 1.0, 0.35),
            );
        }
        if width > 70.0 {
            frame.fill_text(Text {
                content: clip.label.clone(),
                position: Point::new(x + 6.0, y + 4.0),
                color: Color::WHITE,
                size: Pixels(12.0),
                ..Text::default()
            });
        }
    }
}

pub struct TimelineView<'a>(pub &'a Timeline);

impl<Message> canvas::Program<Message> for TimelineView<'_> {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let started = Instant::now();
        let timeline = self.0;
        let clips = timeline
            .cache
            .draw(renderer, bounds.size(), |frame| timeline.paint(frame));
        let mut head = Frame::new(renderer, bounds.size());
        let x = (timeline.playhead - timeline.scroll_seconds) * timeline.pixels_per_second;
        head.fill_rectangle(
            Point::new(x, 0.0),
            Size::new(2.0, bounds.height),
            Color::from_rgb8(255, 90, 90),
        );
        let result = vec![clips, head.into_geometry()];
        timeline
            .metrics
            .canvas_draw(started.elapsed().as_secs_f64() * 1000.0);
        result
    }
}
