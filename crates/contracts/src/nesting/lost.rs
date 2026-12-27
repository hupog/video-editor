use crate::color::CameraLogDto;
use crate::effects::BlendDto;
use crate::graphics::GraphicDto;
use crate::model::{
    ClipDto, ClipKind, ColorDto, LanguageDto, LookDto, LookProperty, TimelineDto, VolumeDto,
};
use crate::montage::AttributeGroup;
use uuid::Uuid;

const PLACED: [LookProperty; 5] = [
    LookProperty::X,
    LookProperty::Y,
    LookProperty::Scale,
    LookProperty::Rotation,
    LookProperty::Opacity,
];

const fn opened(clip: &ClipDto) -> Option<(Uuid, i64)> {
    match clip.kind {
        ClipKind::Nested {
            sequence,
            source_start_ticks,
        } => Some((sequence, source_start_ticks)),
        _ => None,
    }
}

#[expect(
    clippy::float_cmp,
    reason = "an untouched value is exactly the starting one"
)]
fn has_own(clip: &ClipDto, group: AttributeGroup) -> bool {
    match group {
        AttributeGroup::Picture => {
            clip.look != LookDto::default()
                || PLACED
                    .into_iter()
                    .any(|property| clip.is_animated(property))
        }
        AttributeGroup::Color => {
            clip.color != ColorDto::default()
                || clip.lut.is_some()
                || !clip.color_steps.is_empty()
                || clip.camera != CameraLogDto::None
        }
        AttributeGroup::Mask => clip.mask.is_some(),
        AttributeGroup::Sound => clip.volume != VolumeDto::default(),
        AttributeGroup::Speed => clip.speed_percent != 100.0 || !clip.details.is_steady(),
        AttributeGroup::Transition => clip.transition.is_some(),
        AttributeGroup::Effects => !clip.effects.is_empty() || clip.blend != BlendDto::Normal,
        AttributeGroup::Design => clip.graphic != GraphicDto::default(),
        AttributeGroup::Steady => false,
    }
}

impl TimelineDto {
    pub fn lost_by_unnesting(&self, clip: Uuid) -> Vec<AttributeGroup> {
        let clips = || {
            let tracks = self.tracks.iter();
            tracks.flat_map(|track| track.clips.iter().map(move |clip| (track.id, clip)))
        };
        let Some((_, holder)) = clips().find(|(_, own)| own.id == clip) else {
            return Vec::new();
        };
        let Some((sequence, _)) = opened(holder) else {
            return Vec::new();
        };
        let parts: Vec<_> = clips()
            .filter(|(_, own)| {
                own.id == clip || holder.link_id.is_some() && own.link_id == holder.link_id
            })
            .filter(|(_, own)| opened(own).is_some_and(|(other, _)| other == sequence))
            .collect();
        let is_lost = |group: &AttributeGroup| {
            parts.iter().any(|(track, own)| {
                let stays = *group == AttributeGroup::Transition && self.passes_on(*track, own);
                has_own(own, *group) && !stays
            })
        };
        AttributeGroup::ALL.into_iter().filter(is_lost).collect()
    }

    fn passes_on(&self, track: Uuid, holder: &ClipDto) -> bool {
        opened(holder).is_some_and(|(sequence, from)| {
            let nested = self.nested.iter().filter(|own| own.id == sequence);
            let mut tracks = nested.flat_map(|own| &own.tracks);
            let first = tracks
                .find(|own| own.id == track)
                .and_then(|own| own.clips.iter().find(|clip| clip.contains(from)));
            first.is_some_and(|clip| clip.start_ticks < from || clip.transition.is_none())
        })
    }
}

impl AttributeGroup {
    pub const fn name(self, language: LanguageDto) -> &'static str {
        let (spanish, english) = match self {
            Self::Picture => ("Imagen", "Picture"),
            Self::Color => ("Color", "Color"),
            Self::Mask => ("Máscara", "Mask"),
            Self::Sound => ("Sonido", "Sound"),
            Self::Speed => ("Velocidad", "Speed"),
            Self::Transition => ("Transición", "Transition"),
            Self::Effects => ("Efectos", "Effects"),
            Self::Design => ("Diseño del texto", "Text design"),
            Self::Steady => ("Estabilización", "Stabilisation"),
        };
        match language {
            LanguageDto::Spanish => spanish,
            LanguageDto::English => english,
        }
    }
}
