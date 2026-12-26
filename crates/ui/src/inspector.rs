mod effects;
mod sound;
mod steady;
mod titles;

pub(crate) use effects::{PresetMessage, Presets, Section};
pub(crate) use sound::{Fold, Holder};
pub(crate) use steady::steadied;

use crate::brand;
use crate::coloring::Coloring;
use crate::easing;
use crate::editor::Message;
use crate::focus::{button, choices, slider};
use crate::grading::{self, Tone};
use crate::montage::Montage;
use crate::scopes::Scopes;
use crate::style;
use crate::texts::Language;
use crate::timeline::Spot;
use crate::toolbox::{self, Visible};
use contracts::{
    BrandKitDto, CaptionLook, ClipDto, ClipKind, ClipType, ColorDto, ColorStepDto, Curve,
    EffectChangeDto, EffectParameterDto, GraphicDto, KeyDto, KeyframeDto, LookDto, LookProperty,
    LutDto, MaskDto, MaskShapeDto, SoundValueDto, TextStyleDto, TimelineCommandDto, TimelineDto,
    TrackDto, TrackType, TransitionDto, VolumeDto, is_in_use,
};
use iced::widget::{Column, Row, column, row, scrollable, text, text_editor, text_input};
use iced::{Center, Element, Fill};
use std::path::Path;
use std::sync::Arc;
pub(crate) use titles::{Amount, shape_name};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Property {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
    Speed,
    Gain,
    FadeIn,
    FadeOut,
    Duck,
    Exposure,
    Contrast,
    Saturation,
    Temperature,
    Shadows,
    Highlights,
    Vignette,
    Pixelate,
    KeyStrength,
    LutStrength,
    TextSize,
    CaptionHeight,
    TrackGain(usize),
    MaskX,
    MaskY,
    MaskWidth,
    MaskHeight,
    MaskFeather,
    Effect(Uuid, EffectParameterDto),
    TransitionLength,
    Sound(Holder, SoundValueDto),
    Drawn(Amount),
    Steadiness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Picture,
    Mask,
    Effect(Uuid),
    Transition,
}

impl Group {
    const fn of(property: LookProperty) -> Self {
        match property {
            LookProperty::Effect(effect, _) => Self::Effect(effect),
            _ if property.is_of_mask() => Self::Mask,
            _ => Self::Picture,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Inspected {
    pub(crate) clip: Uuid,
    source: ClipDto,
    frame_ticks: i64,
    dragged: Option<(LookProperty, f32)>,
    track: TrackType,
    is_media: bool,
    pub(crate) text: Option<String>,
    writing: Option<text_editor::Content>,
    graphic: GraphicDto,
    look: LookDto,
    color: ColorDto,
    lut: Option<LutDto>,
    volume: VolumeDto,
    speed: f32,
    transition: Option<TransitionDto>,
    text_style: TextStyleDto,
    kit: Arc<BrandKitDto>,
    mixer: Vec<TrackDto>,
    mask: Option<MaskDto>,
    visible: Visible,
    presets: Presets,
    coloring: Coloring,
    unfolded: Option<Section>,
    handles: Option<([i16; 4], Group)>,
    folds: sound::Folds,
}

fn seconds(ticks: i64) -> f32 {
    crate::timeline::seconds(ticks)
}

type Animatable = (&'static str, Property, std::ops::RangeInclusive<f32>, f32);

const fn animatable(property: Property) -> Option<(LookProperty, f32)> {
    Some(match property {
        Property::X => (LookProperty::X, 100.0),
        Property::Y => (LookProperty::Y, 100.0),
        Property::Scale => (LookProperty::Scale, 100.0),
        Property::Rotation => (LookProperty::Rotation, 1.0),
        Property::Opacity => (LookProperty::Opacity, 100.0),
        Property::MaskX => (LookProperty::MaskX, 100.0),
        Property::MaskY => (LookProperty::MaskY, 100.0),
        Property::MaskWidth => (LookProperty::MaskWidth, 100.0),
        Property::MaskHeight => (LookProperty::MaskHeight, 100.0),
        Property::Effect(effect, parameter) => (LookProperty::Effect(effect, parameter), 1.0),
        _ => return None,
    })
}

impl Inspected {
    pub(crate) fn new(track: TrackType, clip: &ClipDto, timeline: &TimelineDto) -> Self {
        Self {
            source: clip.clone(),
            frame_ticks: timeline.frame_ticks,
            text_style: clip
                .graphic
                .design
                .as_deref()
                .unwrap_or(&timeline.text_style)
                .clone(),
            writing: titles::writing(&clip.kind),
            graphic: clip.graphic.clone(),
            kit: Arc::default(),
            dragged: None,
            clip: clip.id,
            track,
            is_media: matches!(clip.kind, ClipKind::Asset { .. } | ClipKind::Nested { .. }),
            text: match &clip.kind {
                ClipKind::Asset { .. }
                | ClipKind::Adjustment
                | ClipKind::Nested { .. }
                | ClipKind::Shape { .. } => None,
                ClipKind::Title { text } | ClipKind::Caption { text, .. } => Some(text.clone()),
            },
            look: clip.look,
            color: clip.color,
            lut: clip.lut.clone(),
            volume: clip.volume,
            speed: clip.speed_percent,
            transition: clip.transition,
            mask: clip.mask,
            visible: Visible::default(),
            presets: Presets::default(),
            coloring: Coloring::default(),
            unfolded: None,
            handles: None,
            folds: sound::Folds::default(),
            mixer: timeline
                .tracks
                .iter()
                .filter(|track| track.kind == TrackType::Audio)
                .map(|track| TrackDto {
                    clips: Vec::new(),
                    name: track.name.clone(),
                    ..*track
                })
                .collect(),
        }
    }

    pub(crate) const fn kind(&self) -> ClipType {
        ClipType::of(&self.source, self.track)
    }

    #[must_use]
    pub(crate) fn showing(self, visible: Visible) -> Self {
        Self { visible, ..self }
    }

    pub(crate) fn show_only(&mut self, visible: Visible) {
        self.visible = visible;
    }

    fn has(&self, option: &str) -> bool {
        let is_used = match option {
            "title.design" => {
                let (own, usual) = (&self.text_style, TextStyleDto::default());
                (own.fill, own.accent, own.size, own.caption_height)
                    != (usual.fill, usual.accent, usual.size, usual.caption_height)
            }
            "title.font" => self.text_style.font.is_some(),
            "sound.mixer" => self.mixer.iter().any(|track| track.gain_db.abs() > 0.0),
            "track.sound-effects" => {
                let mut tracks = self.mixer.iter();
                tracks.any(|track| !track.effects.is_untouched())
            }
            _ => match titles::is_in_use(&self.text_style, option) {
                Some(is_used) => is_used && self.text.is_some(),
                None => is_in_use(&self.source, option),
            },
        };
        is_used || self.visible.shows(option)
    }

    pub(crate) fn set_coloring(&mut self, coloring: Coloring) {
        self.coloring = coloring;
    }

    pub(crate) fn color_steps(&self) -> &[ColorStepDto] {
        &self.source.color_steps
    }

    pub(crate) fn with_kit(self, kit: Arc<BrandKitDto>) -> Self {
        Self { kit, ..self }
    }

    fn moment(&self, playhead: i64) -> Option<i64> {
        let at = playhead - self.source.start_ticks;
        (0..=self.source.duration_ticks).contains(&at).then_some(at)
    }

    fn keyframe_here(&self, property: LookProperty, at: i64) -> Option<KeyframeDto> {
        self.source
            .keyframes_of(property)
            .find(|keyframe| (keyframe.at_ticks - at).abs() * 2 < self.frame_ticks)
            .copied()
    }

    fn shown(&self, property: LookProperty, playhead: i64) -> f32 {
        match self.dragged {
            Some((dragged, value)) if dragged == property => value,
            _ => self
                .source
                .value_at(property, playhead - self.source.start_ticks),
        }
    }

    fn keyframe(&self, property: LookProperty, playhead: i64) -> Option<TimelineCommandDto> {
        let at = self.moment(playhead)?;
        let here = self.keyframe_here(property, at);
        Some(TimelineCommandDto::SetKeyframe {
            clip: self.clip,
            keyframe: KeyframeDto {
                property,
                at_ticks: here.map_or(at, |keyframe| keyframe.at_ticks),
                value: self.shown(property, playhead),
                curve: here.map_or(Curve::Smooth, |keyframe| keyframe.curve),
            },
        })
    }

    pub(crate) fn set(&mut self, property: Property, value: f32) {
        if let Some((look, unit)) = animatable(property) {
            self.dragged = Some((look, value / unit));
        }
        match property {
            Property::X => self.look.x = value / 100.0,
            Property::Y => self.look.y = value / 100.0,
            Property::Scale => self.look.scale = value / 100.0,
            Property::Rotation => self.look.rotation_degrees = value,
            Property::Opacity => self.look.opacity = value / 100.0,
            Property::Speed => self.speed = value,
            Property::Gain => self.volume.gain_db = value,
            Property::FadeIn => self.volume.fade_in_ticks = crate::timeline::ticks(value),
            Property::FadeOut => self.volume.fade_out_ticks = crate::timeline::ticks(value),
            Property::Duck => self.volume.duck_db = value,
            Property::Exposure => self.color.exposure = value,
            Property::Contrast => self.color.contrast = value / 100.0,
            Property::Saturation => self.color.saturation = value / 100.0,
            Property::Temperature => self.color.temperature = value / 100.0,
            Property::Shadows => self.color.shadows = value / 100.0,
            Property::Highlights => self.color.highlights = value / 100.0,
            Property::Vignette => self.color.vignette = value / 100.0,
            Property::Pixelate => self.color.pixelate = value / 100.0,
            Property::TextSize => self.text_style.size = value / 100.0,
            Property::CaptionHeight => self.text_style.caption_height = 1.0 - value / 100.0,
            Property::KeyStrength => self.color.key_strength = value / 100.0,
            Property::MaskX => self.change_mask(|mask| &mut mask.x, value),
            Property::MaskY => self.change_mask(|mask| &mut mask.y, value),
            Property::MaskWidth => self.change_mask(|mask| &mut mask.width, value),
            Property::MaskHeight => self.change_mask(|mask| &mut mask.height, value),
            Property::MaskFeather => self.change_mask(|mask| &mut mask.feather, value),
            Property::Effect(..) => {}
            Property::Sound(holder, amount) => self.turn(holder, amount, value),
            Property::TransitionLength => {
                if let Some(transition) = &mut self.transition {
                    transition.duration_ticks = crate::timeline::ticks(value);
                }
            }
            Property::Drawn(amount) => self.set_amount(amount, value),
            Property::Steadiness => self.set_steadiness(value),
            Property::TrackGain(index) => {
                if let Some(track) = self.mixer.get_mut(index) {
                    track.gain_db = value;
                }
            }
            Property::LutStrength => {
                if let Some(lut) = &mut self.lut {
                    lut.strength = value / 100.0;
                }
            }
        }
    }

    pub(crate) fn command(&self, property: Property, playhead: i64) -> Option<TimelineCommandDto> {
        let clip = self.clip;
        if let Some((look, _)) = animatable(property)
            && self.source.is_animated(look)
        {
            return self.keyframe(look, playhead);
        }
        Some(match property {
            Property::X
            | Property::Y
            | Property::Scale
            | Property::Rotation
            | Property::Opacity => TimelineCommandDto::SetLook {
                clip,
                look: self.look,
            },
            Property::TextSize | Property::CaptionHeight => self.restyled(self.text_style.clone()),
            Property::Drawn(amount) => return self.amount_command(amount),
            Property::Speed => TimelineCommandDto::SetSpeed {
                clip,
                percent: self.speed,
            },
            Property::Gain | Property::FadeIn | Property::FadeOut | Property::Duck => {
                TimelineCommandDto::SetVolume {
                    clip,
                    volume: self.volume,
                }
            }
            Property::Exposure
            | Property::Contrast
            | Property::Saturation
            | Property::Temperature
            | Property::Shadows
            | Property::Highlights
            | Property::Vignette
            | Property::Pixelate
            | Property::KeyStrength => self.color_command(self.color),
            Property::MaskX
            | Property::MaskY
            | Property::MaskWidth
            | Property::MaskHeight
            | Property::MaskFeather => TimelineCommandDto::SetMask {
                clip,
                mask: self.mask,
            },
            Property::Effect(effect, parameter) => TimelineCommandDto::ChangeEffects {
                clip,
                change: EffectChangeDto::SetValue {
                    effect,
                    parameter,
                    value: self.shown(LookProperty::Effect(effect, parameter), playhead),
                },
            },
            Property::TransitionLength => self.transition_command(self.transition),
            Property::TrackGain(index) => self.mixer.get(index)?.command(),
            Property::Sound(holder, _) => return self.turned(holder),
            Property::Steadiness => self.steadiness_command(),
            Property::LutStrength => TimelineCommandDto::SetLut {
                clip,
                lut: self.lut.clone(),
            },
        })
    }

    pub(crate) const fn set_color(&mut self, color: ColorDto) {
        self.color = color;
    }

    pub(crate) const fn chosen_color(&self) -> TimelineCommandDto {
        self.color_command(self.color)
    }

    const fn color_command(&self, color: ColorDto) -> TimelineCommandDto {
        TimelineCommandDto::SetColor {
            clip: self.clip,
            color,
        }
    }

    fn change_mask(&mut self, part: fn(&mut MaskDto) -> &mut f32, percent: f32) {
        if let Some(mask) = &mut self.mask {
            *part(mask) = percent / 100.0;
        }
    }

    fn masking(&self, language: Language, playhead: i64) -> Element<'_, Message> {
        let choice = |label, active, mask: Option<MaskDto>| {
            button(text(label).size(12))
                .padding([4, 8])
                .style(style::toggle(active))
                .on_press(Message::Edit(TimelineCommandDto::SetMask {
                    clip: self.clip,
                    mask,
                }))
        };
        let shape = self.mask.map(|mask| mask.shape);
        let with = |shape| {
            let base = self.mask.unwrap_or_else(|| MaskDto::new(shape));
            Some(MaskDto { shape, ..base })
        };
        let shapes = || {
            choices(
                row![
                    choice(language.pick("No", "No"), shape.is_none(), None),
                    choice(
                        language.pick("Rectángulo", "Rectangle"),
                        shape == Some(MaskShapeDto::Rectangle),
                        with(MaskShapeDto::Rectangle)
                    ),
                    choice(
                        language.pick("Elipse", "Ellipse"),
                        shape == Some(MaskShapeDto::Ellipse),
                        with(MaskShapeDto::Ellipse)
                    ),
                ]
                .spacing(6),
            )
        };
        let follows = self.has("effect.mask-face")
            && !matches!(
                self.source.kind,
                ClipKind::Nested { .. } | ClipKind::Shape { .. }
            );
        let mut content = Column::new()
            .push(heading(language.pick("Máscara", "Mask")))
            .extend(self.has("effect.mask").then(|| shapes().into()))
            .extend(follows.then(|| self.face_mask(language, playhead)))
            .spacing(6);
        let Some(mask) = self.mask else {
            return content.into();
        };
        let inverted = Some(MaskDto {
            inverted: !mask.inverted,
            ..mask
        });
        let (rows, current) = self.animated_rows(
            [
                (
                    language.pick("Centro X", "Center X"),
                    Property::MaskX,
                    0.0..=100.0,
                    1.0,
                ),
                (
                    language.pick("Centro Y", "Center Y"),
                    Property::MaskY,
                    0.0..=100.0,
                    1.0,
                ),
                (
                    language.pick("Ancho", "Width"),
                    Property::MaskWidth,
                    1.0..=200.0,
                    1.0,
                ),
                (
                    language.pick("Alto", "Height"),
                    Property::MaskHeight,
                    1.0..=200.0,
                    1.0,
                ),
            ],
            playhead,
        );
        content = content.push(rows).push(control(
            language.pick("Suavidad", "Feather"),
            Property::MaskFeather,
            0.0..=100.0,
            mask.feather * 100.0,
            1.0,
        ));
        if self.is_mask_animated() {
            content = content.push(self.keyframes(language, playhead, current, Group::Mask));
        }
        let label = language.pick("Invertir", "Invert");
        content.push(choice(label, mask.inverted, inverted)).into()
    }

    fn is_mask_animated(&self) -> bool {
        self.keyframes_shown(Group::Mask).next().is_some()
    }

    fn keyframes_shown(&self, group: Group) -> impl Iterator<Item = &KeyframeDto> {
        self.source
            .keyframes
            .iter()
            .filter(move |keyframe| Group::of(keyframe.property) == group)
    }

    fn face_mask(&self, language: Language, playhead: i64) -> Element<'_, Message> {
        let follow = button(
            text(language.pick(
                "Seguir la cara con la máscara",
                "Follow the face with the mask",
            ))
            .size(12),
        )
        .padding([4, 8])
        .style(style::quiet)
        .on_press(Message::MaskFace(self.clip));
        let mut buttons = row![follow].spacing(6);
        if self.is_mask_animated() {
            let last = self.source.duration_ticks;
            let at_ticks = (playhead - self.source.start_ticks).clamp(0, last);
            buttons = buttons.push(
                button(text(language.pick("Dejar de seguir", "Stop following")).size(12))
                    .padding([4, 8])
                    .style(style::quiet)
                    .on_press(Message::Edit(TimelineCommandDto::HoldMask {
                        clip: self.clip,
                        at_ticks,
                    })),
            );
        }
        let hint = if self.source.kind == ClipKind::Adjustment {
            language.pick(
                "Sigue a la persona del vídeo de debajo. Los colores y el pixelado se aplican dentro de la máscara.",
                "Follows the person in the video below. Colors and pixelation apply inside the mask.",
            )
        } else {
            language.pick(
                "Aquí la máscara recorta el vídeo. Para aclarar o tapar una cara, ponle encima una capa de ajuste.",
                "Here the mask cuts out the video. To brighten or hide a face, put an adjustment layer above it.",
            )
        };
        column![
            buttons.wrap(),
            text(hint).size(11).style(style::muted).width(Fill)
        ]
        .spacing(6)
        .into()
    }

    fn animated_rows(
        &self,
        rows: impl IntoIterator<Item = Animatable>,
        playhead: i64,
    ) -> (Element<'_, Message>, Option<KeyframeDto>) {
        let mut content = Column::new().spacing(6);
        let mut current = None;
        let animates = self.has("clip.keyframes");
        for (label, property, range, step) in rows {
            let Some((look, unit)) = animatable(property) else {
                continue;
            };
            let here = self
                .moment(playhead)
                .and_then(|at| self.keyframe_here(look, at));
            current = current.or(here);
            let value = self.shown(look, playhead) * unit;
            content = content.push(
                Row::new()
                    .extend(animates.then(|| self.diamond(look, here, playhead)))
                    .push(control(label, property, range, value, step))
                    .spacing(4)
                    .align_y(Center),
            );
        }
        (content.into(), current)
    }

    fn wheels(&self, language: Language) -> Element<'_, Message> {
        let wheel = |label, tone| {
            column![grading::wheel(tone, self.color), text(label).size(11)]
                .spacing(4)
                .align_x(Center)
        };
        column![
            heading(language.pick("Tinte por zonas", "Tint by tone")),
            row![
                wheel(language.pick("Sombras", "Shadows"), Tone::Shadows),
                wheel(language.pick("Medios", "Midtones"), Tone::Midtones),
                wheel(language.pick("Luces", "Highlights"), Tone::Highlights),
            ]
            .spacing(8),
        ]
        .spacing(6)
        .into()
    }

    fn curve(&self, language: Language) -> Element<'_, Message> {
        column![
            heading(language.pick("Curva", "Curve")),
            grading::curve(self.color),
            text(language.pick(
                "Arrastra los puntos. Con clic derecho vuelven a su sitio.",
                "Drag the points. Right click puts them back.",
            ))
            .size(11)
            .style(style::muted),
        ]
        .spacing(6)
        .into()
    }

    fn lut(&self, language: Language) -> Element<'_, Message> {
        let mut content = column![heading("LUT (.cube)")].spacing(6);
        let open = button(text(language.pick("Elegir LUT…", "Choose LUT…")).size(12))
            .padding([4, 8])
            .style(style::quiet)
            .on_press(Message::LutOpened);
        let Some(lut) = &self.lut else {
            return content.push(open).into();
        };
        let name = Path::new(&lut.path).file_stem().unwrap_or_default();
        let remove = button(text(language.pick("Quitar", "Remove")).size(12))
            .padding([4, 8])
            .style(style::quiet)
            .on_press(Message::Edit(TimelineCommandDto::SetLut {
                clip: self.clip,
                lut: None,
            }));
        content = content
            .push(text(name.to_string_lossy().into_owned()).size(12))
            .push(row![open, remove].spacing(6))
            .push(control(
                language.pick("Intensidad", "Strength"),
                Property::LutStrength,
                0.0..=100.0,
                lut.strength * 100.0,
                1.0,
            ));
        content.into()
    }

    pub(crate) fn view<'a>(
        &'a self,
        language: Language,
        playhead: i64,
        scopes: Option<&'a Scopes>,
        montage: &'a Montage,
    ) -> Element<'a, Message> {
        let mut content = Column::new().spacing(8).padding(12);
        if let Some(value) = self.text.as_ref().filter(|_| self.has("title.text")) {
            let input = self.writer(language).unwrap_or_else(|| {
                text_input("", value)
                    .on_input(Message::TextTyped)
                    .on_submit(Message::TextAccepted)
                    .size(14)
                    .into()
            });
            content = content
                .push(heading(language.pick("Texto", "Text")))
                .push(input);
        }
        if let ClipKind::Caption { style, .. } = &self.source.kind
            && self.has("title.caption-style")
        {
            content = content.push(self.caption_look(language, *style));
        }
        if self.text.is_some() {
            content = content
                .extend(self.running(language))
                .extend(self.caption_limits(language));
            if self.has("title.own-design") {
                content = content.push(self.whose_design(language));
            }
            content = content.extend(self.design(language));
        }
        content = content
            .extend(self.figure(language))
            .extend(self.motions(language));
        if self.track == TrackType::Video && self.source.kind != ClipKind::Adjustment {
            content = content
                .extend(self.look(language, playhead))
                .extend(self.steadiness(language));
        }
        if self.is_media && self.track == TrackType::Audio {
            content = content
                .extend(self.sound(language))
                .extend(self.track_mixer(language))
                .extend(self.track_effects(language));
        }
        content = content.extend(self.speeds(language, playhead, montage));
        let is_adjustment = self.source.kind == ClipKind::Adjustment;
        if is_adjustment || self.is_media && self.track == TrackType::Video {
            content = content.extend(self.graded(language, playhead, scopes));
        }
        let is_shape = matches!(self.source.kind, ClipKind::Shape { .. });
        if is_shape && self.has("effect.mask") {
            content = content.push(self.masking(language, playhead));
        }
        content = content.extend(self.worked(language, playhead));
        content = content.extend(montage.label(&self.source, language, |id| self.has(id)));
        let spot = Spot::Clip {
            clip: self.clip,
            at: playhead,
        };
        content = content.push(toolbox::more(spot, language));
        scrollable(content).height(Fill).into()
    }

    fn speeds<'a>(
        &'a self,
        language: Language,
        playhead: i64,
        montage: &'a Montage,
    ) -> Vec<Element<'a, Message>> {
        if !self.is_media {
            return Vec::new();
        }
        let constant = self
            .has("speed.constant")
            .then(|| control("%", Property::Speed, 10.0..=400.0, self.speed, 1.0));
        let more = montage.speed(&self.source, playhead, language, |id| self.has(id));
        let own: Vec<_> = constant.into_iter().chain(more).collect();
        if own.is_empty() {
            return own;
        }
        let title = heading(language.pick("Velocidad", "Speed"));
        std::iter::once(title).chain(own).collect()
    }

    fn track_mixer(&self, language: Language) -> Vec<Element<'_, Message>> {
        if !self.has("sound.mixer") {
            return Vec::new();
        }
        let title = heading(language.pick("Mezcla de pistas (dB)", "Track mixer (dB)"));
        let tracks = self.mixer.iter().enumerate().map(|(index, track)| {
            let gain = Property::TrackGain(index);
            control(&track.name, gain, -40.0..=12.0, track.gain_db, 0.5)
        });
        std::iter::once(title).chain(tracks).collect()
    }

    fn graded<'a>(
        &'a self,
        language: Language,
        playhead: i64,
        scopes: Option<&'a Scopes>,
    ) -> Vec<Element<'a, Message>> {
        let mut content = self.color(language);
        if scopes.is_some() || self.has("color.scopes") {
            let toggle = button(text(language.pick("Medidores", "Scopes")).size(12))
                .padding([4, 8])
                .style(style::toggle(scopes.is_some()))
                .on_press(Message::ScopesToggled);
            content.push(toggle.into());
            content.extend(scopes.map(|scopes| scopes.view(language)));
        }
        if self.has("color.wheels") {
            content.push(self.wheels(language));
        }
        if self.has("color.curve") {
            content.push(self.curve(language));
        }
        if self.has("color.lut") {
            content.push(self.lut(language));
        }
        let has = |option: &str| self.has(option);
        content.extend(self.coloring.panel(&self.source, &has, language));
        if self.has("effect.mask") || self.has("effect.mask-face") {
            content.push(self.masking(language, playhead));
        }
        content
    }

    fn look(&self, language: Language, playhead: i64) -> Option<Element<'_, Message>> {
        let rows = [
            ("X", Property::X, -100.0..=100.0, 0.5),
            ("Y", Property::Y, -100.0..=100.0, 0.5),
            (
                language.pick("Escala", "Scale"),
                Property::Scale,
                10.0..=400.0,
                1.0,
            ),
            (
                language.pick("Rotación", "Rotation"),
                Property::Rotation,
                -180.0..=180.0,
                1.0,
            ),
            (
                language.pick("Opacidad", "Opacity"),
                Property::Opacity,
                0.0..=100.0,
                1.0,
            ),
        ];
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|(_, property, ..)| {
                self.has(match property {
                    Property::Scale => "clip.scale",
                    Property::Rotation => "clip.rotation",
                    Property::Opacity => "clip.opacity",
                    _ => "clip.position",
                })
            })
            .collect();
        let follows =
            matches!(self.source.kind, ClipKind::Asset { .. }) && self.has("clip.follow-face");
        if rows.is_empty() && !follows {
            return None;
        }
        let (rows, current) = self.animated_rows(rows, playhead);
        let mut content = column![heading(language.pick("Imagen", "Picture")), rows].spacing(6);
        if follows {
            content = content.push(
                row![
                    button(text(language.pick("Seguir la cara", "Follow the face")).size(12))
                        .style(style::quiet)
                        .on_press(Message::FollowFace(self.clip)),
                    text(language.pick(
                        "Encuadra a la persona. Sustituye X e Y.",
                        "Frames the person. Replaces X and Y.",
                    ))
                    .size(11)
                    .style(style::muted)
                    .width(Fill),
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        if self.keyframes_shown(Group::Picture).next().is_some() {
            content = content.push(self.keyframes(language, playhead, current, Group::Picture));
        }
        Some(content.into())
    }

    fn diamond(
        &self,
        property: LookProperty,
        here: Option<KeyframeDto>,
        playhead: i64,
    ) -> Element<'_, Message> {
        let command = match here {
            Some(keyframe) => Some(TimelineCommandDto::RemoveKeyframe {
                clip: self.clip,
                property,
                at_ticks: keyframe.at_ticks,
            }),
            None => self.keyframe(property, playhead),
        };
        let mark = if here.is_some() { "◆" } else { "◇" };
        button(text(mark).size(12))
            .padding([2, 6])
            .style(style::toggle(self.source.is_animated(property)))
            .on_press_maybe(command.map(Message::Edit))
            .into()
    }

    fn keyframes(
        &self,
        language: Language,
        playhead: i64,
        current: Option<KeyframeDto>,
        group: Group,
    ) -> Element<'_, Message> {
        let at = playhead - self.source.start_ticks;
        let times = || {
            self.keyframes_shown(group)
                .map(|keyframe| keyframe.at_ticks)
                .filter(|at| (0..=self.source.duration_ticks).contains(at))
        };
        let near = self.frame_ticks / 2;
        let previous = times().filter(|time| *time < at - near).max();
        let next = times().filter(|time| *time > at + near).min();
        let jump = |mark: &'static str, to: Option<i64>| {
            button(text(mark).size(12))
                .padding([4, 8])
                .style(style::quiet)
                .on_press_maybe(to.map(|to| Message::JumpedTo(self.source.start_ticks + to)))
        };
        let content = row![
            text(language.pick("Fotogramas clave", "Keyframes"))
                .size(12)
                .style(style::muted)
                .width(Fill),
            jump("‹", previous),
            jump("›", next),
        ]
        .spacing(6)
        .align_y(Center);
        let mut content = column![content].spacing(6);
        if let Some(keyframe) = current {
            content = content.push(effects::curve_choices(
                keyframe.curve,
                group,
                language,
                self.has("effect.curve"),
            ));
            if matches!(keyframe.curve, Curve::Custom(_)) {
                let curve = self.drawn_curve(group).unwrap_or(keyframe.curve);
                content = content.push(easing::editor(curve, group, language));
            }
        }
        content.into()
    }

    pub(crate) fn curves(
        &self,
        curve: Curve,
        group: Group,
        playhead: i64,
    ) -> Vec<TimelineCommandDto> {
        if group == Group::Transition {
            let changed = self
                .transition
                .map(|known| TransitionDto { curve, ..known });
            return vec![self.transition_command(changed)];
        }
        let Some(at) = self.moment(playhead) else {
            return Vec::new();
        };
        let near = |keyframe: &&KeyframeDto| (keyframe.at_ticks - at).abs() * 2 < self.frame_ticks;
        self.keyframes_shown(group)
            .filter(near)
            .map(|keyframe| TimelineCommandDto::SetKeyframe {
                clip: self.clip,
                keyframe: KeyframeDto { curve, ..*keyframe },
            })
            .collect()
    }

    fn design(&self, language: Language) -> Vec<Element<'_, Message>> {
        let style = &self.text_style;
        let is_own = self.has_own_design();
        let restyled = |style| Message::Edit(self.restyled(style));
        let mut content = Vec::new();
        if self.has("title.brand-template") && !is_own {
            let missing = self
                .visible
                .is_revealed("title.brand-template")
                .then(|| brand::no_templates(language));
            content.extend(brand::template_choice(&self.kit, language).or(missing));
        }
        if self.has("title.font") {
            content.push(brand::font_choice(&self.kit, style, language, restyled));
        }
        if self.has("title.design") {
            content.push(brand::colors_of(&self.kit, style, language, restyled));
            content.push(control(
                language.pick("Tamaño", "Size"),
                Property::TextSize,
                40.0..=250.0,
                style.size * 100.0,
                5.0,
            ));
            content.push(control(
                language.pick("Altura subt.", "Caption height"),
                Property::CaptionHeight,
                5.0..=95.0,
                (1.0 - style.caption_height) * 100.0,
                1.0,
            ));
            let keep = language.pick(
                "Usar este diseño en los vídeos nuevos",
                "Use this design in new videos",
            );
            let keep = button(text(keep).size(12))
                .style(style::quiet)
                .on_press(Message::SaveBrand);
            content.push(keep.into());
        }
        content.extend(self.details(language));
        let title = if is_own {
            language.pick("Diseño solo de este texto", "Design of this text only")
        } else {
            language.pick("Diseño de todos los textos", "Design of every text")
        };
        titled(title, content)
    }

    pub(crate) fn text_style(&self) -> TextStyleDto {
        self.text_style.clone()
    }

    fn caption_look(&self, language: Language, current: CaptionLook) -> Element<'_, Message> {
        let options = [
            (language.pick("Bloque", "Block"), CaptionLook::Block),
            (language.pick("Karaoke", "Karaoke"), CaptionLook::Karaoke),
            (
                language.pick("Palabra a palabra", "Word by word"),
                CaptionLook::Word,
            ),
        ];
        let buttons = options.into_iter().fold(row![], |row, (label, look)| {
            row.push(
                button(text(label).size(12))
                    .padding([4, 8])
                    .style(style::toggle(current == look))
                    .on_press(Message::Edit(TimelineCommandDto::SetCaptionLook {
                        clip: self.clip,
                        look,
                    })),
            )
        });
        column![
            heading(language.pick("Estilo de todos los subtítulos", "Style of every caption")),
            choices(buttons.spacing(6)),
        ]
        .spacing(6)
        .into()
    }

    fn sound(&self, language: Language) -> Vec<Element<'_, Message>> {
        let volume = &self.volume;
        let mut content = Vec::new();
        if self.has("sound.gain") {
            let gain = control("dB", Property::Gain, -40.0..=12.0, volume.gain_db, 0.5);
            content.push(gain);
        }
        if self.has("sound.fades") {
            let fade =
                |label, property, ticks| control(label, property, 0.0..=5.0, seconds(ticks), 0.1);
            content.push(fade(
                language.pick("Entrada", "Fade in"),
                Property::FadeIn,
                volume.fade_in_ticks,
            ));
            content.push(fade(
                language.pick("Salida", "Fade out"),
                Property::FadeOut,
                volume.fade_out_ticks,
            ));
        }
        if self.has("sound.duck") {
            content.push(control(
                language.pick("Al hablar −dB", "Speech −dB"),
                Property::Duck,
                0.0..=30.0,
                volume.duck_db,
                1.0,
            ));
            let hint = language.pick(
                "Para música: baja sola mientras suena voz en otros clips.",
                "For music: it gets quieter while other clips have speech.",
            );
            content.push(text(hint).size(11).style(style::muted).into());
        }
        if self.has("sound.clean-voice") {
            content.push(self.voice_cleaner(language));
        }
        content.extend(self.clip_effects(language));
        titled(language.pick("Sonido", "Sound"), content)
    }

    fn voice_cleaner(&self, language: Language) -> Element<'_, Message> {
        let volume = self.volume;
        let label = language.pick("Limpiar ruido de la voz", "Remove noise from the voice");
        button(text(label).size(12))
            .padding([4, 8])
            .style(style::toggle(volume.clean_voice))
            .on_press(Message::Edit(TimelineCommandDto::SetVolume {
                clip: self.clip,
                volume: VolumeDto {
                    clean_voice: !volume.clean_voice,
                    ..volume
                },
            }))
            .into()
    }

    fn color(&self, language: Language) -> Vec<Element<'_, Message>> {
        let color = &self.color;
        let pick = |spanish, english| language.pick(spanish, english);
        let percent = |value: f32| value * 100.0;
        let rows = [
            (
                "color.exposure",
                pick("Exposición", "Exposure"),
                Property::Exposure,
                -3.0..=3.0,
                color.exposure,
                0.05,
            ),
            (
                "color.contrast",
                pick("Contraste", "Contrast"),
                Property::Contrast,
                0.0..=200.0,
                percent(color.contrast),
                1.0,
            ),
            (
                "color.saturation",
                pick("Saturación", "Saturation"),
                Property::Saturation,
                0.0..=200.0,
                percent(color.saturation),
                1.0,
            ),
            (
                "color.temperature",
                pick("Temperatura", "Temperature"),
                Property::Temperature,
                -50.0..=50.0,
                percent(color.temperature),
                1.0,
            ),
            (
                "color.tones",
                pick("Sombras", "Shadows"),
                Property::Shadows,
                -200.0..=200.0,
                percent(color.shadows),
                5.0,
            ),
            (
                "color.tones",
                pick("Luces", "Highlights"),
                Property::Highlights,
                -200.0..=200.0,
                percent(color.highlights),
                5.0,
            ),
            (
                "effect.vignette",
                pick("Viñeta", "Vignette"),
                Property::Vignette,
                0.0..=100.0,
                percent(color.vignette),
                1.0,
            ),
            (
                "effect.pixelate",
                pick("Pixelado", "Pixelation"),
                Property::Pixelate,
                0.0..=100.0,
                percent(color.pixelate),
                1.0,
            ),
        ];
        let shown = rows
            .into_iter()
            .filter(|(option, ..)| self.has(option))
            .map(|(_, label, property, range, value, step)| {
                control(label, property, range, value, step)
            })
            .collect();
        let mut content = titled(pick("Color", "Color"), shown);
        if self.has("effect.chroma") {
            content.push(self.key(language));
        }
        content
    }

    fn key(&self, language: Language) -> Element<'_, Message> {
        let options = [
            (language.pick("No", "No"), KeyDto::None),
            (language.pick("Verde", "Green"), KeyDto::Green),
            (language.pick("Azul", "Blue"), KeyDto::Blue),
        ];
        let buttons = options.into_iter().fold(row![], |row, (label, key)| {
            let color = ColorDto { key, ..self.color };
            row.push(
                button(text(label).size(12))
                    .padding([4, 8])
                    .style(style::toggle(self.color.key == key))
                    .on_press(Message::Edit(TimelineCommandDto::SetColor {
                        clip: self.clip,
                        color,
                    })),
            )
        });
        let mut content = column![
            heading(language.pick("Quitar fondo de color", "Remove a colored background")),
            choices(buttons.spacing(6)),
        ]
        .spacing(6);
        if self.color.key != KeyDto::None {
            content = content.push(control(
                language.pick("Intensidad", "Strength"),
                Property::KeyStrength,
                0.0..=100.0,
                self.color.key_strength * 100.0,
                1.0,
            ));
        }
        content.into()
    }
}

fn titled<'a>(title: &'a str, content: Vec<Element<'a, Message>>) -> Vec<Element<'a, Message>> {
    let title = (!content.is_empty()).then(|| heading(title));
    title.into_iter().chain(content).collect()
}

pub(crate) fn heading(label: &str) -> Element<'_, Message> {
    text(label).size(13).style(style::muted).into()
}

fn control(
    label: &str,
    property: Property,
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    step: f32,
) -> Element<'_, Message> {
    let shown = if step < 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.0}")
    };
    row![
        text(label).size(12).width(76),
        slider(range, value, move |value| Message::Adjusting(
            property, value
        ))
        .step(step)
        .on_release(Message::Adjusted(property)),
        text(shown).size(12).width(44),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{PickedByDto, StartSetDto, TICKS_PER_SECOND, ToolViewDto};
    use iced_test::Simulator;

    const FRAME: i64 = TICKS_PER_SECOND / 30;

    pub(super) fn zooming() -> Inspected {
        let keyframe = |at_ticks, value| KeyframeDto {
            property: LookProperty::Scale,
            at_ticks,
            value,
            curve: Curve::Linear,
        };
        let clip = ClipDto {
            id: Uuid::now_v7(),
            start_ticks: 10 * TICKS_PER_SECOND,
            duration_ticks: 4 * TICKS_PER_SECOND,
            kind: ClipKind::Title {
                text: "Hola".into(),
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
            keyframes: vec![keyframe(0, 1.0), keyframe(2 * TICKS_PER_SECOND, 2.0)],
            effects: Vec::new(),
            blend: contracts::BlendDto::Normal,
            details: contracts::ClipDetailsDto::default(),
            color_steps: Vec::new(),
            camera: contracts::CameraLogDto::None,
            graphic: GraphicDto::default(),
        };
        let timeline = TimelineDto {
            project_id: Uuid::now_v7(),
            revision: 1,
            width: 1080,
            height: 1920,
            frame_ticks: FRAME,
            duration_ticks: 20 * TICKS_PER_SECOND,
            tracks: Vec::new(),
            can_undo: false,
            can_redo: false,
            markers: Vec::new(),
            text_style: TextStyleDto::default(),
            is_branded: true,
            has_brand_clips: false,
            missing_font: None,
            nested: Vec::new(),
        };
        Inspected::new(TrackType::Video, &clip, &timeline)
    }

    pub(super) fn tall(inspected: &Inspected, playhead: i64) -> Simulator<'_, Message> {
        let size = iced::Size::new(420.0, 2400.0);
        let montage: &Montage = Box::leak(Box::default());
        let view = inspected.view(Language::Spanish, playhead, None, montage);
        Simulator::with_size(iced::Settings::default(), size, view)
    }

    pub(super) fn pressed(inspected: &Inspected, playhead: i64, label: &str) -> Vec<Message> {
        let mut screen = tall(inspected, playhead);
        screen.click(label).unwrap();
        screen.into_messages().collect()
    }

    #[test]
    fn only_the_chosen_options_and_those_in_use_are_shown() {
        let mut inspected = zooming();
        inspected.source.kind = ClipKind::Nested {
            sequence: Uuid::now_v7(),
            source_start_ticks: 0,
        };
        inspected.is_media = true;
        inspected.text = None;
        let mut none = ToolViewDto::of(StartSetDto::Basic, PickedByDto::User);
        for option in contracts::options() {
            none.pin(option, false);
        }
        inspected.show_only(Visible::of(none.clone()));
        let shows = |inspected: &Inspected, label: &str| tall(inspected, 0).find(label).is_ok();
        assert!(shows(&inspected, "Escala") && shows(&inspected, "Más opciones…"));
        for hidden in ["Rotación", "Exposición", "Máscara", "Color", "Curva"] {
            assert!(!shows(&inspected, hidden), "{hidden}");
        }
        inspected.source.mask = Some(MaskDto::new(MaskShapeDto::Ellipse));
        inspected.mask = inspected.source.mask;
        inspected.source.color.curve[0] = 0.1;
        assert!(shows(&inspected, "Máscara") && shows(&inspected, "Curva"));
        none.pin(contracts::option("color.exposure").unwrap(), true);
        inspected.show_only(Visible::of(none));
        assert!(shows(&inspected, "Exposición") && !shows(&inspected, "Contraste"));
    }

    #[test]
    fn moving_an_animated_slider_adds_a_keyframe_where_the_playhead_is() {
        let mut inspected = zooming();
        inspected.set(Property::Scale, 170.0);
        let command = inspected.command(Property::Scale, 11 * TICKS_PER_SECOND);
        let Some(TimelineCommandDto::SetKeyframe { keyframe, .. }) = command else {
            panic!("expected a keyframe, got {command:?}");
        };
        assert_eq!(keyframe.at_ticks, TICKS_PER_SECOND);
        assert!((keyframe.value - 1.7).abs() < 1e-4);
        assert!(inspected.command(Property::Scale, 0).is_none());
        assert!(matches!(
            inspected.command(Property::Opacity, 0),
            Some(TimelineCommandDto::SetLook { .. })
        ));
    }

    #[test]
    fn a_followed_mask_is_adjusted_where_the_playhead_is_and_can_be_stopped() {
        let second = TICKS_PER_SECOND;
        let start = 10 * second;
        let mut inspected = zooming();
        inspected.source.kind = ClipKind::Adjustment;
        inspected.mask = Some(MaskDto::new(MaskShapeDto::Ellipse));
        inspected.source.mask = inspected.mask;
        let fixed = tall(&inspected, start).click("Dejar de seguir").is_err();
        assert!(fixed);
        let asked = pressed(&inspected, start, "Seguir la cara con la máscara");
        assert!(matches!(asked[..], [Message::MaskFace(clip)] if clip == inspected.clip));
        inspected.set(Property::MaskX, 30.0);
        assert!(matches!(
            inspected.command(Property::MaskX, start),
            Some(TimelineCommandDto::SetMask { mask: Some(mask), .. }) if (mask.x - 0.3).abs() < 1e-4
        ));

        inspected.source.keyframes.push(KeyframeDto {
            property: LookProperty::MaskX,
            at_ticks: 0,
            value: 0.4,
            curve: Curve::Linear,
        });
        let command = inspected.command(Property::MaskX, start + second);
        let Some(TimelineCommandDto::SetKeyframe { keyframe, .. }) = command else {
            panic!("expected a keyframe, got {command:?}");
        };
        assert_eq!(keyframe.property, LookProperty::MaskX);
        assert_eq!(keyframe.at_ticks, second);
        assert!((keyframe.value - 0.3).abs() < 1e-4);
        assert_eq!(inspected.curves(Curve::Hold, Group::Mask, start).len(), 1);
        let stopped = pressed(&inspected, start + second, "Dejar de seguir");
        assert!(matches!(
            stopped[..],
            [Message::Edit(TimelineCommandDto::HoldMask { at_ticks, .. })] if at_ticks == second
        ));
    }

    #[test]
    fn diamonds_remove_the_keyframe_and_the_arrows_visit_the_others() {
        let inspected = zooming();
        let start = 10 * TICKS_PER_SECOND;
        let removed = pressed(&inspected, start, "◆");
        assert!(matches!(
            removed[..],
            [Message::Edit(TimelineCommandDto::RemoveKeyframe {
                property: LookProperty::Scale,
                at_ticks: 0,
                ..
            })]
        ));
        let visited = pressed(&inspected, start, "›");
        assert!(
            matches!(visited[..], [Message::JumpedTo(at)] if at == start + 2 * TICKS_PER_SECOND)
        );
        let curve = pressed(&inspected, start, "Fija");
        assert!(matches!(
            curve[..],
            [Message::CurveChosen(Curve::Hold, Group::Picture)]
        ));
        assert_eq!(
            inspected.curves(Curve::Hold, Group::Picture, start).len(),
            1
        );
        assert!(pressed(&inspected, 0, "◇").is_empty());
    }
}
