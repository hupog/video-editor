use super::{Losses, file_name};
use contracts::LossKindDto;
use domain::{
    Animated, Asset, AssetId, BlendMode, CameraLog, Canvas, Clip, ColorAdjust, Content, Direction,
    Fit, FrameRate, Speed, TimeCode, Timeline, Track, TrackKind, Transform,
};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Medium {
    pub(crate) name: String,
    pub(crate) place: PathBuf,
    pub(crate) start: TimeCode,
    pub(crate) duration: Option<TimeCode>,
    pub(crate) size: Option<(u32, u32)>,
    pub(crate) rate: Option<FrameRate>,
    pub(crate) has_picture: bool,
    pub(crate) has_sound: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shown {
    Medium(usize),
    Title(String),
}

#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of a cut in another editor"
)]
pub(crate) struct Cut {
    pub(crate) shown: Shown,
    pub(crate) name: String,
    pub(crate) start: TimeCode,
    pub(crate) duration: TimeCode,
    pub(crate) source_start: TimeCode,
    pub(crate) speed: Speed,
    pub(crate) enabled: bool,
    pub(crate) has_picture: bool,
    pub(crate) has_sound: bool,
    pub(crate) fills: bool,
    pub(crate) gain_db: f32,
}

impl Cut {
    pub(crate) fn end(&self) -> TimeCode {
        self.start + self.duration
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lane {
    pub(crate) number: i32,
    pub(crate) cuts: Vec<Cut>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Montage {
    pub(crate) name: String,
    pub(crate) size: Option<(u32, u32)>,
    pub(crate) rate: Option<FrameRate>,
    pub(crate) media: Vec<Medium>,
    pub(crate) lanes: Vec<Lane>,
    pub(crate) markers: Vec<(TimeCode, String)>,
    pub(crate) losses: Losses,
}

fn moves_or_differs(clip: &Clip) -> bool {
    let plain = Transform {
        fit: clip.transform.fit,
        ..Transform::default()
    };
    clip.transform != plain
        || clip.color != ColorAdjust::default()
        || clip.lut.is_some()
        || !clip.color_steps.is_empty()
        || clip.camera != CameraLog::None
        || clip.mask.is_some()
        || !clip.effects.is_empty()
        || !clip.graphic.is_plain()
        || clip.blend != BlendMode::Normal
        || clip.steady.is_some()
}

fn gain(clip: &Clip, losses: &mut Losses) -> f32 {
    let sound = &clip.sound;
    let has_more = sound.fade_in > TimeCode::ZERO
        || sound.fade_out > TimeCode::ZERO
        || sound.duck_db != 0.0
        || sound.clean_voice;
    if !sound.effects.is_neutral() {
        losses.add(LossKindDto::SoundEffects);
    }
    let is_fixed = matches!(sound.gain_db, Animated::Fixed(_));
    if has_more || !is_fixed {
        losses.add(LossKindDto::SoundLevels);
    }
    sound.gain_db.sample(TimeCode::ZERO)
}

fn is_same_part(picture: &Clip, sound: &Clip) -> bool {
    picture.link.is_some()
        && picture.link == sound.link
        && (picture.start, picture.duration) == (sound.start, sound.duration)
        && picture.content == sound.content
        && (picture.pace.direction, &picture.pace.ramp) == (sound.pace.direction, &sound.pace.ramp)
        && picture.disabled == sound.disabled
}

struct Taking<'a> {
    canvas: Canvas,
    assets: &'a [Asset],
    used: Vec<AssetId>,
    losses: Losses,
}

impl Taking<'_> {
    fn medium(&mut self, asset: AssetId) -> usize {
        let known = self.used.iter().position(|used| *used == asset);
        known.unwrap_or_else(|| {
            self.used.push(asset);
            self.used.len() - 1
        })
    }

    fn played(&mut self, clip: &Clip, length: Option<TimeCode>) -> Option<(TimeCode, Speed)> {
        let start = clip.source_range()?.start();
        if clip.pace.direction != Direction::Forward {
            self.losses.add(LossKindDto::Reversed);
            let last = length.map_or(start, |length| length - clip.duration);
            return Some((start.min(last).max(TimeCode::ZERO), Speed::NORMAL));
        }
        let constant = clip.speed()?;
        if clip.pace.keep_pitch && !clip.is_plain() {
            self.losses.add(LossKindDto::KeptPitch);
        }
        if clip.pace.is_steady() {
            return Some((start, constant));
        }
        self.losses.add(LossKindDto::SpeedChanges);
        let millis = |time: TimeCode| u32::try_from(time.as_millis()).ok();
        let average = millis(clip.consumed(clip.duration)).zip(millis(clip.duration));
        let average = average.and_then(|(played, shown)| Speed::new(played, shown).ok());
        Some((start, average.unwrap_or(constant)))
    }

    fn cut(&mut self, track: &Track, clip: &Clip, sound: Option<&Clip>) -> Option<Cut> {
        let rate = self.canvas.frame_rate;
        let start = rate.snap(clip.start);
        let duration = rate.snap(clip.end()) - start;
        if duration <= TimeCode::ZERO {
            return None;
        }
        let heard = track.kind == TrackKind::Audio;
        let (shown, name, source_start, speed) = match &clip.content {
            Content::Asset { asset_id, .. } => {
                let asset = self.assets.iter().find(|asset| asset.id == *asset_id)?;
                let (source_start, speed) = self.played(clip, asset.info.duration)?;
                let name = file_name(&asset.path.to_string_lossy());
                let medium = self.medium(*asset_id);
                (Shown::Medium(medium), name, source_start, speed)
            }
            Content::Title { title } => (
                Shown::Title(title.text.clone()),
                title.text.lines().next().unwrap_or_default().to_owned(),
                TimeCode::ZERO,
                Speed::NORMAL,
            ),
            Content::Shape { .. } => {
                self.losses.add(LossKindDto::Shapes);
                return None;
            }
            Content::Adjustment | Content::Caption { .. } | Content::Nested { .. } => return None,
        };
        if clip.transition_in.is_some() {
            self.losses.add(LossKindDto::Transitions);
        }
        if moves_or_differs(clip) {
            self.losses.add(LossKindDto::Looks);
        }
        let level = if heard { Some(clip) } else { sound };
        Some(Cut {
            shown,
            name,
            start,
            duration,
            source_start,
            speed,
            enabled: !clip.disabled && !track.state.muted && !track.state.hidden,
            has_picture: !heard,
            has_sound: level.is_some(),
            fills: clip.transform.fit == Fit::Cover,
            gain_db: level.map_or(0.0, |clip| gain(clip, &mut self.losses)),
        })
    }
}

fn number(position: usize) -> i32 {
    i32::try_from(position).unwrap_or(i32::MAX)
}

pub(crate) fn taken(name: &str, timeline: &Timeline, assets: &[Asset]) -> Montage {
    let nested = timeline.clips().map(|(_, clip)| &clip.content);
    let nested = nested.filter(|content| matches!(content, Content::Nested { .. }));
    let nested = nested.count();
    let flat = timeline.unnested();
    let mut taking = Taking {
        canvas: *flat.canvas(),
        assets,
        used: Vec::new(),
        losses: Losses::default(),
    };
    taking.losses.add_many(LossKindDto::Nested, nested);
    let kept = flat.clips().map(|(_, clip)| &clip.content);
    let kept = kept.filter(|content| matches!(content, Content::Nested { .. }));
    let kept = kept.count();
    taking.losses.add_many(LossKindDto::PacedNested, kept);
    let sounds: Vec<_> = flat
        .clips()
        .filter(|(track, _)| track.kind == TrackKind::Audio && !track.state.muted)
        .collect();
    let of_kind = |kind| flat.tracks().iter().filter(move |track| track.kind == kind);
    let worked = of_kind(TrackKind::Audio)
        .filter(|track| !track.clips.is_empty() && !track.state.effects.is_neutral());
    taking
        .losses
        .add_many(LossKindDto::SoundEffects, worked.count());
    let mut joined = Vec::new();
    let mut lanes = Vec::new();
    for (track, position) in of_kind(TrackKind::Video).zip(0..) {
        let mut lane = Lane {
            number: number(position),
            cuts: Vec::new(),
        };
        for clip in &track.clips {
            if clip.content == Content::Adjustment {
                taking.losses.add(LossKindDto::Adjustments);
            }
            let sound = sounds.iter().map(|(_, sound)| *sound);
            let mut sound = sound.filter(|sound| is_same_part(clip, sound));
            let sound = sound.next().filter(|_| !track.state.hidden);
            joined.extend(sound.map(|sound| sound.id));
            lane.cuts.extend(taking.cut(track, clip, sound));
        }
        lanes.push(lane);
    }
    for (track, position) in of_kind(TrackKind::Audio).zip(1..) {
        let alone = track.clips.iter().filter(|clip| !joined.contains(&clip.id));
        let cuts = alone.filter_map(|clip| taking.cut(track, clip, None));
        lanes.push(Lane {
            number: -number(position),
            cuts: cuts.collect(),
        });
    }
    let captions = of_kind(TrackKind::Caption).map(|track| track.clips.len());
    taking
        .losses
        .add_many(LossKindDto::Captions, captions.sum());
    lanes.retain(|lane| !lane.cuts.is_empty());
    let known = taking.used.iter();
    let media = known.filter_map(|id| assets.iter().find(|asset| asset.id == *id));
    Montage {
        name: name.to_owned(),
        size: Some((taking.canvas.width, taking.canvas.height)),
        rate: Some(taking.canvas.frame_rate),
        media: media.map(medium).collect(),
        lanes,
        markers: flat
            .markers()
            .iter()
            .map(|marker| (marker.at, marker.label.clone()))
            .collect(),
        losses: taking.losses,
    }
}

fn medium(asset: &Asset) -> Medium {
    let info = &asset.info;
    let facts = asset.facts();
    let turned = info.rotation_degrees.rem_euclid(180) != 0;
    let size = if turned {
        (info.height, info.width)
    } else {
        (info.width, info.height)
    };
    Medium {
        name: file_name(&asset.path.to_string_lossy()),
        place: asset.path.clone(),
        start: TimeCode::ZERO,
        duration: info.duration,
        size: (facts.has_video && size.0 > 0).then_some(size),
        rate: info.frame_rate,
        has_picture: facts.has_video,
        has_sound: facts.has_audio,
    }
}
