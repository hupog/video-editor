use crate::effects::ActiveEffect;
use domain::{
    Animated, AssetId, BlendMode, CameraLog, Clip, ClipId, ColorAdjust, ColorStepId, Content,
    EffectKind, Fit, Lut, Mask, MaskShape, Reveal, SequenceId, Shape, Steadied, Steadier, StyleId,
    TextStyle, TimeCode, Timeline, Track, TrackKind, Transform, TransitionKind, Word,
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
    Swap(Box<Swap<'a>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Swap<'a> {
    pub kind: TransitionKind,
    pub progress: f32,
    pub before: Option<Layer<'a>>,
    pub after: Option<Layer<'a>>,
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
    pub(crate) fn at(mask: &Mask, elapsed: TimeCode, steadied: Option<Steadied>) -> Self {
        let place = [mask.x.sample(elapsed), mask.y.sample(elapsed)];
        let shown = steadied.filter(|_| mask.follows);
        let zoom = shown.map_or(1.0, |shown| shown.view.zoom);
        let [x, y] = shown.map_or(place, |shown| shown.view.shown_at(place, shown.tallness));
        Self {
            shape: mask.shape,
            x,
            y,
            width: mask.width.sample(elapsed) * zoom,
            height: mask.height.sample(elapsed) * zoom,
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
    pub effects: Vec<ActiveEffect>,
    pub blend: BlendMode,
    pub camera: CameraLog,
    pub steady: Option<Steadier<'a>>,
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
            && self.effects.is_empty()
            && self.blend == BlendMode::Normal
    }

    pub fn reveal(&mut self, step: ColorStepId) {
        let found = self.effects.iter_mut().position(|own| own.reveal(step));
        if let Some(place) = found {
            self.effects.truncate(place + 1);
        }
        match &mut self.source {
            LayerSource::Nested(inner) => inner.iter_mut().for_each(|own| own.reveal(step)),
            LayerSource::Swap(swap) => {
                let sides = swap.before.iter_mut().chain(&mut swap.after);
                sides.for_each(|own| own.reveal(step));
            }
            _ => {}
        }
    }

    pub fn with_nested(&self) -> Vec<&Self> {
        let mut found = vec![self];
        match &self.source {
            LayerSource::Nested(inner) => found.extend(inner.iter().flat_map(Self::with_nested)),
            LayerSource::Swap(swap) => {
                let sides = swap.before.iter().chain(&swap.after);
                found.extend(sides.flat_map(Self::with_nested));
            }
            _ => {}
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
            if let Content::Nested { sequence, .. } = &clip.content
                && let Some((inner, _)) = self.inside(clip, *sequence)
            {
                let within = |at| clip.source_at(at - clip.start).unwrap_or_default();
                let (from, to) = (within(from), within(to));
                inner.gather(from.min(to), from.max(to), found);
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
        let progress = transition.easing.ease(progress).clamp(0.0, 1.0);
        let is_adjustment = |layer: &Option<Layer<'_>>| {
            let source = layer.as_ref().map(|layer| &layer.source);
            source == Some(&LayerSource::Adjustment)
        };
        if is_adjustment(&outgoing) || is_adjustment(&incoming) {
            layers.extend(outgoing);
            layers.extend(incoming.map(|layer| Layer {
                opacity: layer.opacity * progress,
                ..layer
            }));
            return;
        }
        layers.extend(swapped(
            self.key(clip),
            transition.kind,
            progress,
            (outgoing, incoming),
        ));
    }

    fn layer(&self, clip: &'a Clip, time: TimeCode) -> Layer<'a> {
        let elapsed = time - clip.start;
        let frame = self.timeline.canvas().frame_rate.frame_duration();
        let moment = |elapsed| clip.shown_at(elapsed, frame).unwrap_or_default();
        let graphic = &clip.graphic;
        let pose = graphic.pose(elapsed, clip.duration);
        let progress = graphic.progress(elapsed, clip.duration);
        let source = match &clip.content {
            Content::Asset { asset_id, .. } => LayerSource::Media {
                asset: *asset_id,
                time: moment(elapsed),
                from: moment(TimeCode::ZERO),
            },
            Content::Nested { sequence, .. } => {
                let inner = self.inside(clip, *sequence);
                LayerSource::Nested(inner.map_or_else(Vec::new, |(inner, length)| {
                    let time = moment(elapsed);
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
        let steady = self.timeline.steadier(clip);
        let steps = clip.color_steps.iter();
        let mut masks = clip
            .mask
            .iter()
            .chain(steps.filter_map(|step| step.mask.as_ref()));
        let steadied = steady
            .filter(|_| masks.any(|mask| mask.follows))
            .map(|own| own.at(moment(elapsed)));
        let transform = &clip.transform;
        let shown = || clip.effects.iter().filter(|effect| effect.enabled);
        let is_whole = shown().any(|effect| effect.kind == EffectKind::BackgroundFill);
        Layer {
            clip: self.key(clip),
            source,
            fit: if is_whole {
                Fit::Contain
            } else {
                transform.fit
            },
            x: transform.x.sample(elapsed) + pose.x,
            y: transform.y.sample(elapsed) + pose.y,
            scale: transform.scale.sample(elapsed) * pose.scale,
            rotation_degrees: transform.rotation.sample(elapsed),
            opacity: transform.opacity.sample(elapsed).clamp(0.0, 1.0) * pose.opacity,
            color: clip.color,
            lut: clip.lut.as_ref(),
            mask: clip
                .mask
                .as_ref()
                .map(|mask| MaskArea::at(mask, elapsed, steadied)),
            effects: clip
                .color_steps
                .iter()
                .filter(|step| step.enabled)
                .map(|step| ActiveEffect::graded(step, elapsed, steadied))
                .chain(shown().map(|effect| ActiveEffect::at(effect, elapsed)))
                .collect(),
            blend: clip.blend,
            camera: clip.camera,
            steady,
        }
    }
}

fn swapped<'a>(
    clip: ClipId,
    kind: TransitionKind,
    progress: f32,
    (before, after): (Option<Layer<'a>>, Option<Layer<'a>>),
) -> Option<Layer<'a>> {
    let blend_of = |side: &Option<Layer<'_>>| side.as_ref().map(|layer| layer.blend);
    let (old, new) = (blend_of(&before), blend_of(&after));
    let blend = if progress < 0.5 {
        old.or(new)
    } else {
        new.or(old)
    };
    let alone = |side: Option<Layer<'a>>| {
        side.filter(|layer| layer.opacity > 0.0).map(|layer| Layer {
            blend: BlendMode::Normal,
            ..layer
        })
    };
    let swap = Swap {
        kind,
        progress,
        before: alone(before),
        after: alone(after),
    };
    Some(Layer {
        clip: clip.within(clip),
        source: LayerSource::Swap(Box::new(swap)),
        fit: Fit::Contain,
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotation_degrees: 0.0,
        opacity: 1.0,
        color: ColorAdjust::default(),
        lut: None,
        mask: None,
        effects: Vec::new(),
        blend: blend?,
        camera: CameraLog::None,
        steady: None,
    })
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
        second.transition_in = Some(Transition::new(kind, ms(400)));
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

    fn moment(layer: Option<&Layer<'_>>) -> Option<i64> {
        layer.map(|layer| {
            let LayerSource::Media { time, .. } = layer.source else {
                panic!("only media was added");
            };
            time.as_millis()
        })
    }

    #[test]
    fn a_transition_keeps_the_previous_clip_running_until_it_ends() {
        let timeline = two_clips(TransitionKind::Dissolve);
        let single = |time| {
            let layers = layers_at(&timeline, ms(time));
            assert_eq!(layers.len(), 1);
            moment(layers.first())
        };
        assert_eq!(single(900), Some(900));
        assert_eq!(single(1400), Some(5400));
        assert_eq!(layers_at(&timeline, ms(2000)), []);
        let layers = layers_at(&timeline, ms(1100));
        let [
            Layer {
                source: LayerSource::Swap(swap),
                ..
            },
        ] = &layers[..]
        else {
            panic!("expected one transition, got {layers:?}");
        };
        assert_eq!(moment(swap.before.as_ref()), Some(1100));
        assert_eq!(moment(swap.after.as_ref()), Some(5100));
        assert!((swap.progress - 0.25).abs() < 1e-4);
        assert_eq!(layers[0].with_nested().len(), 3);
    }

    #[test]
    fn a_filled_background_shows_the_whole_picture_while_it_is_on() {
        let mut clip = two_clips(TransitionKind::Iris).tracks()[0].clips[0].clone();
        let fill = domain::Effect::new(EffectKind::BackgroundFill);
        for (enabled, fit) in [(true, Fit::Contain), (false, Fit::Cover)] {
            clip.effects = vec![domain::Effect {
                enabled,
                ..fill.clone()
            }];
            let timeline = two_clips(TransitionKind::Iris);
            let scope = Scope {
                timeline: &timeline,
                tracks: timeline.tracks(),
                holder: None,
            };
            let layer = scope.layer(&clip, ms(0));
            assert_eq!(
                (layer.fit, layer.effects.len()),
                (fit, usize::from(enabled))
            );
        }
    }
}
