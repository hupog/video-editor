use domain::{
    Animated, AssetId, Clip, ClipId, ColorAdjust, Content, Fit, Lut, Mask, MaskShape, Reveal,
    SequenceId, Shape, StyleId, TextStyle, TimeCode, Timeline, Track, TrackKind, Transform,
    TransitionKind, Word,
};
use std::borrow::Cow;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub enum LayerSource<'a> {
    Media {
        asset: AssetId,
        time: TimeCode,
        from: TimeCode,
    },
    Title {
        text: Cow<'a, str>,
        design: Option<&'a TextStyle>,
        reveal: Reveal,
        rolled: Option<f32>,
    },
    Adjustment,
    Shape {
        shape: &'a Shape,
        filled: Option<f32>,
    },
    Caption {
        words: &'a [Word],
        style: &'a StyleId,
        elapsed: TimeCode,
        design: Option<&'a TextStyle>,
        reveal: Reveal,
    },
    Nested(Vec<Layer<'a>>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskArea {
    pub shape: MaskShape,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub feather: f32,
    pub inverted: bool,
}

impl MaskArea {
    fn at(mask: &Mask, elapsed: TimeCode) -> Self {
        Self {
            shape: mask.shape,
            x: mask.x.sample(elapsed),
            y: mask.y.sample(elapsed),
            width: mask.width.sample(elapsed),
            height: mask.height.sample(elapsed),
            feather: mask.feather,
            inverted: mask.inverted,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer<'a> {
    pub clip: ClipId,
    pub source: LayerSource<'a>,
    pub fit: Fit,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation_degrees: f32,
    pub opacity: f32,
    pub color: ColorAdjust,
    pub lut: Option<&'a Lut>,
    pub mask: Option<MaskArea>,
}

impl Layer<'_> {
    fn is_unchanged(&self) -> bool {
        let plain = Transform::default();
        let same = |value: f32, property: &Animated| {
            (value - property.sample(TimeCode::ZERO)).abs() <= f32::EPSILON
        };
        same(self.x, &plain.x)
            && same(self.y, &plain.y)
            && same(self.scale, &plain.scale)
            && same(self.rotation_degrees, &plain.rotation)
            && same(self.opacity, &plain.opacity)
            && self.color == ColorAdjust::default()
            && self.lut.is_none()
            && self.mask.is_none()
    }

    pub fn with_nested(&self) -> Vec<&Self> {
        let mut found = vec![self];
        if let LayerSource::Nested(inner) = &self.source {
            found.extend(inner.iter().flat_map(Self::with_nested));
        }
        found
    }
}

pub fn layers_at(timeline: &Timeline, time: TimeCode) -> Vec<Layer<'_>> {
    let scope = Scope {
        timeline,
        tracks: timeline.tracks(),
        holder: None,
    };
    scope.layers(time, time)
}

pub fn clips_near(timeline: &Timeline, time: TimeCode, margin: TimeCode) -> HashSet<ClipId> {
    let scope = Scope {
        timeline,
        tracks: timeline.tracks(),
        holder: None,
    };
    let mut found = HashSet::new();
    scope.gather(time - margin, time + margin, &mut found);
    found
}

#[derive(Clone, Copy)]
struct Scope<'a> {
    timeline: &'a Timeline,
    tracks: &'a [Track],
    holder: Option<ClipId>,
}

impl<'a> Scope<'a> {
    fn key(&self, clip: &Clip) -> ClipId {
        self.holder.map_or(clip.id, |holder| clip.id.within(holder))
    }

    fn inside(&self, clip: &Clip, sequence: SequenceId) -> Option<(Self, TimeCode)> {
        let sequence = self.timeline.sequence(sequence)?;
        let inner = Self {
            tracks: sequence.tracks(),
            holder: Some(self.key(clip)),
            ..*self
        };
        Some((inner, sequence.duration()))
    }

    fn gather(&self, from: TimeCode, to: TimeCode, found: &mut HashSet<ClipId>) {
        let clips = self.tracks.iter().flat_map(|track| &track.clips);
        for clip in clips.filter(|clip| clip.start <= to && from <= clip.end()) {
            found.insert(self.key(clip));
            if let Content::Nested {
                sequence,
                source_start,
                speed,
            } = &clip.content
                && let Some((inner, _)) = self.inside(clip, *sequence)
            {
                let within = |at| *source_start + speed.timeline_to_source(at - clip.start);
                inner.gather(within(from), within(to), found);
            }
        }
    }

    fn layers(&self, time: TimeCode, shown: TimeCode) -> Vec<Layer<'a>> {
        let of_kind = |kind| {
            self.tracks
                .iter()
                .filter(move |track| track.kind == kind && !track.state.hidden)
        };
        let mut pictures = Vec::new();
        let mut captions = Vec::new();
        for track in of_kind(TrackKind::Video).chain(of_kind(TrackKind::Caption)) {
            let mut found = Vec::new();
            if let Some(clip) = track.clip_at(shown) {
                self.add_clip(&mut found, track, clip, time);
            }
            for layer in found.into_iter().filter(|layer| layer.opacity > 0.0) {
                let is_unchanged = layer.is_unchanged();
                match layer.source {
                    LayerSource::Nested(inner) if is_unchanged => {
                        for layer in inner {
                            if matches!(layer.source, LayerSource::Caption { .. }) {
                                captions.push(layer);
                            } else {
                                pictures.push(layer);
                            }
                        }
                    }
                    LayerSource::Caption { .. } => captions.push(layer),
                    _ => pictures.push(layer),
                }
            }
        }
        pictures.extend(captions);
        pictures
    }

    fn add_clip(
        &self,
        layers: &mut Vec<Layer<'a>>,
        track: &'a Track,
        clip: &'a Clip,
        time: TimeCode,
    ) {
        let incoming = (!clip.disabled).then(|| self.layer(clip, time));
        let active = clip
            .transition_in
            .filter(|transition| time - clip.start < transition.duration);
        let Some(transition) = active else {
            layers.extend(incoming);
            return;
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a transition needs no more than f32 precision"
        )]
        let progress = ((time - clip.start).as_seconds() / transition.duration.as_seconds())
            .clamp(0.0, 1.0) as f32;
        let outgoing = track
            .clips
            .iter()
            .find(|other| other.end() == clip.start && !other.disabled)
            .map(|other| self.layer(other, time));
        let (before, after) = match transition.kind {
            TransitionKind::Dissolve => ((0.0, 1.0), (0.0, progress)),
            TransitionKind::FadeThroughBlack => (
                (0.0, (1.0 - progress * 2.0).max(0.0)),
                (0.0, (progress * 2.0 - 1.0).max(0.0)),
            ),
            TransitionKind::SlideLeft => ((-progress, 1.0), (1.0 - progress, 1.0)),
        };
        for (candidate, (shift, opacity)) in [(outgoing, before), (incoming, after)] {
            if let Some(mut layer) = candidate {
                layer.x += shift;
                layer.opacity *= opacity;
                layers.push(layer);
            }
        }
    }

    fn layer(&self, clip: &'a Clip, time: TimeCode) -> Layer<'a> {
        let elapsed = time - clip.start;
        let graphic = &clip.graphic;
        let pose = graphic.pose(elapsed, clip.duration);
        let progress = graphic.progress(elapsed, clip.duration);
        let source = match &clip.content {
            Content::Asset {
                asset_id,
                source_start,
                speed,
            } => LayerSource::Media {
                asset: *asset_id,
                time: *source_start + speed.timeline_to_source(elapsed),
                from: *source_start,
            },
            Content::Nested {
                sequence,
                source_start,
                speed,
            } => {
                let inner = self.inside(clip, *sequence);
                LayerSource::Nested(inner.map_or_else(Vec::new, |(inner, length)| {
                    let time = *source_start + speed.timeline_to_source(elapsed);
                    let last = length - TimeCode::from_ticks(1);
                    let shown = if elapsed < clip.duration {
                        time
                    } else {
                        time.min(last)
                    };
                    inner.layers(time, shown)
                }))
            }
            Content::Title { title } => LayerSource::Title {
                text: graphic
                    .count
                    .map_or(Cow::Borrowed(title.text.as_str()), |count| {
                        Cow::Owned(count.written(&title.text, progress))
                    }),
                design: graphic.design.as_deref(),
                reveal: pose.reveal,
                rolled: graphic.rolls.then_some(progress),
            },
            Content::Shape { shape } => LayerSource::Shape {
                shape,
                filled: shape.fills_up.then_some(progress),
            },
            Content::Adjustment => LayerSource::Adjustment,
            Content::Caption { words, style } => LayerSource::Caption {
                words,
                style,
                elapsed,
                design: graphic.design.as_deref(),
                reveal: pose.reveal,
            },
        };
        let transform = &clip.transform;
        Layer {
            clip: self.key(clip),
            source,
            fit: transform.fit,
            x: transform.x.sample(elapsed) + pose.x,
            y: transform.y.sample(elapsed) + pose.y,
            scale: transform.scale.sample(elapsed) * pose.scale,
            rotation_degrees: transform.rotation.sample(elapsed),
            opacity: transform.opacity.sample(elapsed).clamp(0.0, 1.0) * pose.opacity,
            color: clip.color,
            lut: clip.lut.as_ref(),
            mask: clip.mask.as_ref().map(|mask| MaskArea::at(mask, elapsed)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{
        AssetCatalog, AssetFacts, Canvas, EditCommand, Placement, Speed, TrackId, Transition, apply,
    };

    fn ms(value: i64) -> TimeCode {
        TimeCode::from_millis(value)
    }

    fn two_clips(kind: TransitionKind) -> Timeline {
        let asset = AssetId::generate();
        let track = TrackId::generate();
        let clip = |start, source| {
            Clip::new(
                ClipId::generate(),
                ms(start),
                ms(1000),
                Content::Asset {
                    asset_id: asset,
                    source_start: ms(source),
                    speed: Speed::NORMAL,
                },
            )
        };
        let mut second = clip(1000, 5000);
        second.transition_in = Some(Transition {
            kind,
            duration: ms(400),
        });
        let catalog = AssetCatalog::from([(
            asset,
            AssetFacts {
                duration: Some(ms(60_000)),
                has_video: true,
                has_audio: false,
            },
        )]);
        apply(
            &Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap(),
            &[
                EditCommand::AddTrack {
                    id: track,
                    kind: TrackKind::Video,
                    name: "V1".into(),
                    index: 0,
                },
                EditCommand::AddClips {
                    clips: vec![(track, clip(0, 0)), (track, second)],
                    placement: Placement::Strict,
                },
            ],
            &catalog,
        )
        .unwrap()
    }

    fn shown(timeline: &Timeline, time: i64) -> Vec<(i64, f32, f32)> {
        layers_at(timeline, ms(time))
            .iter()
            .map(|layer| {
                let LayerSource::Media { time, .. } = layer.source else {
                    panic!("only media was added");
                };
                (time.as_millis(), layer.x, layer.opacity)
            })
            .collect()
    }

    #[test]
    fn a_dissolve_keeps_the_previous_clip_running_below() {
        let timeline = two_clips(TransitionKind::Dissolve);
        assert_eq!(shown(&timeline, 900), [(900, 0.0, 1.0)]);
        assert_eq!(
            shown(&timeline, 1100),
            [(1100, 0.0, 1.0), (5100, 0.0, 0.25)]
        );
        assert_eq!(shown(&timeline, 1400), [(5400, 0.0, 1.0)]);
        assert_eq!(shown(&timeline, 2000), []);
    }

    #[test]
    fn fades_and_slides_change_opacity_and_position() {
        let fade = two_clips(TransitionKind::FadeThroughBlack);
        assert_eq!(shown(&fade, 1100), [(1100, 0.0, 0.5)]);
        assert_eq!(shown(&fade, 1300), [(5300, 0.0, 0.5)]);
        let slide = two_clips(TransitionKind::SlideLeft);
        assert_eq!(shown(&slide, 1100), [(1100, -0.25, 1.0), (5100, 0.75, 1.0)]);
    }
}
