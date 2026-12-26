use super::ClipType;
use crate::color::{CameraLogDto, ColorLineDto, ColorStepDto};
use crate::effects::BlendDto;
use crate::model::{
    CaptionLook, ClipDto, ClipKind, ColorDto, KeyDto, LookDto, LookProperty, TextStyleDto,
    TrackType, VolumeDto,
};

impl ClipType {
    pub const fn of(clip: &ClipDto, track: TrackType) -> Self {
        match (&clip.kind, track) {
            (ClipKind::Title { .. }, _) => Self::Title,
            (ClipKind::Caption { .. }, _) => Self::Caption,
            (ClipKind::Adjustment, _) => Self::Adjustment,
            (_, TrackType::Audio) => Self::Sound,
            (ClipKind::Asset { .. }, _) => Self::Video,
            (ClipKind::Nested { .. }, _) => Self::Nested,
            (ClipKind::Shape { .. }, _) => Self::Shape,
        }
    }
}

#[expect(
    clippy::float_cmp,
    reason = "an untouched value is exactly the starting one"
)]
pub fn is_in_use(clip: &ClipDto, id: &str) -> bool {
    let (look, color, volume) = (&clip.look, &clip.color, &clip.volume);
    let (still, plain, quiet) = (
        LookDto::default(),
        ColorDto::default(),
        VolumeDto::default(),
    );
    let stepped = |has: fn(&ColorStepDto) -> bool| clip.color_steps.iter().any(has);
    let animated = |property| clip.is_animated(property);
    let (own, usual) = (clip.graphic.design.as_deref(), TextStyleDto::default());
    match id {
        "clip.disable" => clip.disabled,
        "clip.open-nested" | "clip.unnest" => matches!(clip.kind, ClipKind::Nested { .. }),
        "clip.position" => {
            (look.x, look.y) != (still.x, still.y)
                || animated(LookProperty::X)
                || animated(LookProperty::Y)
        }
        "clip.scale" => look.scale != still.scale || animated(LookProperty::Scale),
        "clip.rotation" => {
            look.rotation_degrees != still.rotation_degrees || animated(LookProperty::Rotation)
        }
        "clip.opacity" => look.opacity != still.opacity || animated(LookProperty::Opacity),
        "clip.keyframes" => !clip.keyframes.is_empty(),
        "speed.constant" => clip.speed_percent != 100.0,
        "effect.mask" => clip.mask.is_some(),
        "effect.mask-face" => clip.keyframes.iter().any(|key| key.property.is_of_mask()),
        "effect.vignette" => color.vignette != plain.vignette,
        "effect.pixelate" => color.pixelate != plain.pixelate,
        "effect.chroma" => color.key != KeyDto::None,
        "transition.start" => clip.transition.is_some(),
        "color.exposure" => color.exposure != plain.exposure,
        "color.contrast" => color.contrast != plain.contrast,
        "color.saturation" => color.saturation != plain.saturation,
        "color.temperature" => color.temperature != plain.temperature,
        "color.tones" => (color.shadows, color.highlights) != (plain.shadows, plain.highlights),
        "color.wheels" => {
            [color.shadow_tint, color.midtone_tint, color.highlight_tint] != [[0.0; 3]; 3]
        }
        "color.curve" => color.curve != plain.curve,
        "color.lut" => clip.lut.is_some(),
        "color.steps" => !clip.color_steps.is_empty(),
        "color.curves" => stepped(|step| step.curves.has(ColorLineDto::TONES)),
        "color.hue-curves" => stepped(|step| step.curves.has(ColorLineDto::CHANGES)),
        "color.tone" => stepped(|step| step.tone.is_some()),
        "color.looks" => stepped(|step| !step.look.is_empty()),
        "color.camera" => clip.camera != CameraLogDto::None,
        "sound.gain" => volume.gain_db != quiet.gain_db,
        "sound.fades" => {
            (volume.fade_in_ticks, volume.fade_out_ticks)
                != (quiet.fade_in_ticks, quiet.fade_out_ticks)
        }
        "sound.duck" => volume.duck_db != quiet.duck_db,
        "sound.clean-voice" => volume.clean_voice,
        "sound.equalizer" => volume.effects.equalizer.is_some(),
        "sound.compressor" => volume.effects.compressor.is_some(),
        "sound.noise-gate" => volume.effects.gate.is_some(),
        "sound.de-esser" => volume.effects.de_esser.is_some(),
        "sound.reverb" => volume.effects.reverb.is_some(),
        "sound.pan" => volume.effects.pan_percent != 0.0,
        "title.text" => matches!(clip.kind, ClipKind::Title { .. } | ClipKind::Caption { .. }),
        "title.own-design" => clip.graphic.design.is_some(),
        "title.outline" => own.is_some_and(|own| {
            (own.outline, own.outline_width) != (usual.outline, usual.outline_width)
        }),
        "title.shadow" => own.is_some_and(|own| own.shadow.is_some()),
        "title.background" => own.is_some_and(|own| own.background.is_some()),
        "title.layout" => own.is_some_and(|own| {
            own.align != usual.align
                || [own.letter_spacing, own.line_spacing, own.rest_size]
                    != [usual.letter_spacing, usual.line_spacing, usual.rest_size]
        }),
        "title.motion" => clip.graphic.entrance.or(clip.graphic.exit).is_some(),
        "title.shape" => matches!(clip.kind, ClipKind::Shape { .. }),
        "title.credits" => clip.graphic.rolls,
        "title.counter" => clip.graphic.count.is_some(),
        "title.caption-style" => {
            matches!(&clip.kind, ClipKind::Caption { style, .. } if *style != CaptionLook::Block)
        }
        "effect.blend" => clip.blend != BlendDto::Normal,
        "clip.group" => clip.details.group.is_some(),
        "clip.name" => clip.details.name.is_some(),
        "clip.tint" => clip.details.tint.is_some(),
        "speed.freeze" => clip.details.still,
        "speed.backwards" => clip.details.backward,
        "speed.ramp" => !clip.details.ramp.is_empty(),
        "speed.keep-pitch" => clip.details.keep_pitch,
        "effect.stabilise" => clip.details.steady.is_some(),
        "effect.curve" => clip.keyframes.iter().any(|key| key.curve.is_shaped()),
        _ => {
            let effects = &clip.effects;
            effects.iter().any(|effect| effect.kind.option_id() == id)
                || clip
                    .transition
                    .is_some_and(|transition| transition.style.option_id() == id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{EffectDto, EffectKindDto};
    use crate::model::{
        Curve, MaskDto, MaskShapeDto, TICKS_PER_SECOND, TransitionDto, TransitionStyle,
    };
    use crate::options::options;
    use uuid::Uuid;

    fn video() -> ClipDto {
        ClipDto {
            id: Uuid::nil(),
            start_ticks: 0,
            duration_ticks: TICKS_PER_SECOND,
            kind: ClipKind::Asset {
                asset_id: Uuid::nil(),
                source_start_ticks: 0,
            },
            link_id: None,
            disabled: false,
            speed_percent: 100.0,
            look: LookDto::default(),
            color: ColorDto::default(),
            lut: None,
            mask: None,
            volume: VolumeDto::default(),
            transition: None,
            keyframes: Vec::new(),
            effects: Vec::new(),
            blend: BlendDto::Normal,
            details: crate::ClipDetailsDto::default(),
            color_steps: Vec::new(),
            camera: CameraLogDto::None,
            graphic: crate::GraphicDto::default(),
        }
    }

    fn used(clip: &ClipDto) -> Vec<&'static str> {
        options()
            .map(|option| option.id)
            .filter(|id| is_in_use(clip, id))
            .collect()
    }

    #[test]
    fn a_new_clip_uses_nothing_and_a_changed_one_uses_what_changed() {
        let mut clip = video();
        assert_eq!(used(&clip), [""; 0]);
        clip.mask = Some(MaskDto::new(MaskShapeDto::Ellipse));
        clip.color.curve[2] = 0.1;
        clip.transition = Some(TransitionDto {
            style: TransitionStyle::Dissolve,
            duration_ticks: 1,
            curve: Curve::Linear,
        });
        clip.speed_percent = 50.0;
        clip.volume.duck_db = 6.0;
        clip.volume.effects.pan_percent = -20.0;
        clip.blend = BlendDto::Screen;
        clip.effects.push(EffectDto {
            id: Uuid::nil(),
            kind: EffectKindDto::Glow,
            enabled: true,
            values: Vec::new(),
            colors: Vec::new(),
        });
        assert_eq!(
            used(&clip),
            [
                "speed.constant",
                "effect.mask",
                "transition.start",
                "color.curve",
                "sound.duck",
                "effect.blend",
                "effect.glow",
                "transition.dissolve",
                "sound.pan"
            ]
        );
    }

    #[test]
    fn a_video_and_its_sound_have_different_options() {
        let clip = video();
        assert_eq!(ClipType::of(&clip, TrackType::Video), ClipType::Video);
        assert_eq!(ClipType::of(&clip, TrackType::Audio), ClipType::Sound);
    }
}
