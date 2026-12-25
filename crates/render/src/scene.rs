use domain::{
    AssetId, Clip, ClipId, ColorAdjust, Content, Fit, Lut, Mask, MaskShape, StyleId, TimeCode,
    Timeline, Title, Track, TrackKind, TransitionKind, Word,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerSource<'a> {
    Media {
        asset: AssetId,
        time: TimeCode,
    },
    Title(&'a Title),
    Adjustment,
    Caption {
        words: &'a [Word],
        style: &'a StyleId,
        elapsed: TimeCode,
    },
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

#[derive(Clone, Copy, Debug, PartialEq)]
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

pub fn layers_at(timeline: &Timeline, time: TimeCode) -> Vec<Layer<'_>> {
    let of_kind = |kind| {
        timeline
            .tracks()
            .iter()
            .filter(move |track| track.kind == kind && !track.state.hidden)
    };
    let mut layers = Vec::new();
    for track in of_kind(TrackKind::Video).chain(of_kind(TrackKind::Caption)) {
        if let Some(clip) = track.clip_at(time) {
            add_clip(&mut layers, track, clip, time);
        }
    }
    layers.retain(|layer| layer.opacity > 0.0);
    layers
}

fn add_clip<'a>(layers: &mut Vec<Layer<'a>>, track: &'a Track, clip: &'a Clip, time: TimeCode) {
    let incoming = (!clip.disabled).then(|| layer(clip, time));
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
        .map(|other| layer(other, time));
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

fn layer(clip: &Clip, time: TimeCode) -> Layer<'_> {
    let elapsed = time - clip.start;
    let source = match &clip.content {
        Content::Asset {
            asset_id,
            source_start,
            speed,
        } => LayerSource::Media {
            asset: *asset_id,
            time: *source_start + speed.timeline_to_source(elapsed),
        },
        Content::Title { title } => LayerSource::Title(title),
        Content::Adjustment => LayerSource::Adjustment,
        Content::Caption { words, style } => LayerSource::Caption {
            words,
            style,
            elapsed,
        },
    };
    let transform = &clip.transform;
    Layer {
        clip: clip.id,
        source,
        fit: transform.fit,
        x: transform.x.sample(elapsed),
        y: transform.y.sample(elapsed),
        scale: transform.scale.sample(elapsed),
        rotation_degrees: transform.rotation.sample(elapsed),
        opacity: transform.opacity.sample(elapsed).clamp(0.0, 1.0),
        color: clip.color,
        lut: clip.lut.as_ref(),
        mask: clip.mask.as_ref().map(|mask| MaskArea::at(mask, elapsed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{
        AssetCatalog, AssetFacts, Canvas, EditCommand, Placement, SequenceId, Speed, TrackId,
        Transition, apply,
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
