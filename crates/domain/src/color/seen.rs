use super::ColorStep;
use crate::effects::BlendMode;
use crate::ids::{ClipId, ColorStepId};
use crate::timeline::{Clip, ColorAdjust, Content, Timeline, TrackKind, Transform};

impl Timeline {
    #[must_use]
    pub fn without_color(&self) -> Self {
        let mut plain = self.clone();
        let nested = plain.nested.iter_mut().map(|sequence| &mut sequence.tracks);
        let tracks = nested.chain([&mut plain.tracks]).flatten();
        for clip in tracks.flat_map(|track| &mut track.clips) {
            clip.color = ColorAdjust {
                pixelate: clip.color.pixelate,
                key: clip.color.key,
                key_strength: clip.color.key_strength,
                ..ColorAdjust::default()
            };
            clip.lut = None;
            clip.color_steps.clear();
        }
        plain
    }

    #[must_use]
    pub fn before_step(&self, id: ClipId, step: ColorStepId) -> Self {
        self.showing_only(id, |clip| {
            let steps = &mut clip.color_steps;
            let place = steps.iter().position(|own| own.id == step);
            steps.truncate(place.unwrap_or(steps.len()));
        })
    }

    #[must_use]
    pub fn measured(&self, id: ClipId, is_kept: impl Fn(&ColorStep) -> bool) -> Self {
        self.showing_only(id, |clip| {
            clip.color_steps.retain(|step| is_kept(step));
            clip.transform = Transform::default();
            clip.mask = None;
            clip.color.vignette = 0.0;
        })
    }

    fn showing_only(&self, id: ClipId, change: impl FnOnce(&mut Clip)) -> Self {
        let mut shown = self.clone();
        let holds = |clips: &[Clip]| clips.iter().position(|clip| clip.id == id);
        let found = shown
            .tracks
            .iter()
            .enumerate()
            .find_map(|(index, track)| Some((index, holds(&track.clips)?)));
        let Some((track, clip)) = found else {
            return shown;
        };
        let is_layer = matches!(shown.tracks[track].clips[clip].content, Content::Adjustment);
        for (index, other) in shown.tracks.iter_mut().enumerate() {
            let is_seen = if is_layer {
                index <= track && other.kind == TrackKind::Video
            } else {
                index == track
            };
            other.state.hidden = other.state.hidden && index != track || !is_seen;
        }
        let clip = &mut shown.tracks[track].clips[clip];
        clip.disabled = false;
        clip.effects.clear();
        clip.transition_in = None;
        clip.blend = BlendMode::Normal;
        change(clip);
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{SequenceId, TrackId};
    use crate::time::TimeCode;
    use crate::timeline::{Canvas, Track};

    fn layered() -> (Timeline, [ClipId; 3]) {
        let ids = [(); 3].map(|()| ClipId::generate());
        let mut timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
        for id in ids {
            let mut track = Track::new(TrackId::generate(), TrackKind::Video, "V");
            let length = TimeCode::from_millis(1000);
            let mut clip = Clip::new(id, TimeCode::ZERO, length, Content::Adjustment);
            clip.color.exposure = 1.0;
            clip.color.pixelate = 0.5;
            clip.color_steps = [ColorStep::BALANCE, "a", "b"].map(ColorStep::named).into();
            track.clips.push(clip);
            timeline.tracks.push(track);
        }
        (timeline, ids)
    }

    #[test]
    fn the_picture_without_color_keeps_everything_else() {
        let (timeline, ids) = layered();
        let plain = timeline.without_color();
        let clip = plain.clip(ids[1]).unwrap().1;
        assert_eq!(clip.color_steps, []);
        assert_eq!((clip.color.exposure, clip.color.pixelate), (0.0, 0.5));
    }

    #[test]
    fn a_step_is_measured_before_it_and_without_what_is_above() {
        let (timeline, ids) = layered();
        let step = timeline.clip(ids[1]).unwrap().1.color_steps[1].id;
        let seen = timeline.before_step(ids[1], step);
        let hidden: Vec<_> = seen.tracks.iter().map(|own| own.state.hidden).collect();
        assert_eq!(hidden, [false, false, true]);
        assert_eq!(seen.clip(ids[1]).unwrap().1.color_steps.len(), 1);
        assert_eq!(seen.clip(ids[0]).unwrap().1.color_steps.len(), 3);
        let measured = timeline.measured(ids[2], |step| step.name != ColorStep::BALANCE);
        assert_eq!(measured.clip(ids[2]).unwrap().1.color_steps.len(), 2);
    }
}
