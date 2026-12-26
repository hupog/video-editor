use crate::editor::Message;
use crate::focus::{button, choices, slider};
use crate::grading::{self, Tone};
use crate::montage::Montage;
use crate::scopes::Scopes;
use crate::style;
use crate::texts::Language;
use contracts::{
    CaptionLook, ClipDto, ClipKind, ColorDto, Curve, KeyDto, KeyframeDto, LookDto, LookProperty,
    LutDto, MaskDto, MaskShapeDto, TICKS_PER_SECOND, TextStyleDto, TimelineCommandDto, TimelineDto,
    TrackDto, TrackType, TransitionDto, TransitionStyle, VolumeDto,
};
use iced::widget::{Column, column, row, scrollable, text, text_input};
use iced::{Center, Element, Fill};
use std::path::Path;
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
    look: LookDto,
    color: ColorDto,
    lut: Option<LutDto>,
    volume: VolumeDto,
    speed: f32,
    transition: Option<TransitionDto>,
    text_style: TextStyleDto,
    mixer: Vec<TrackDto>,
    mask: Option<MaskDto>,
}

fn seconds(ticks: i64) -> f32 {
    crate::timeline::seconds(ticks)
}

const SWATCHES: [[u8; 3]; 8] = [
    [255, 255, 255],
    [20, 20, 24],
    [255, 213, 46],
    [255, 122, 48],
    [240, 66, 82],
    [120, 220, 130],
    [72, 156, 255],
    [178, 120, 255],
];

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
        _ => return None,
    })
}

impl Inspected {
    pub(crate) fn new(track: TrackType, clip: &ClipDto, timeline: &TimelineDto) -> Self {
        Self {
            source: clip.clone(),
            frame_ticks: timeline.frame_ticks,
            text_style: timeline.text_style,
            dragged: None,
            clip: clip.id,
            track,
            is_media: matches!(clip.kind, ClipKind::Asset { .. } | ClipKind::Nested { .. }),
            text: match &clip.kind {
                ClipKind::Asset { .. } | ClipKind::Adjustment | ClipKind::Nested { .. } => None,
                ClipKind::Title { text } | ClipKind::Caption { text, .. } => Some(text.clone()),
            },
            look: clip.look,
            color: clip.color,
            lut: clip.lut.clone(),
            volume: clip.volume,
            speed: clip.speed_percent,
            transition: clip.transition,
            mask: clip.mask,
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
            Property::TextSize | Property::CaptionHeight => TimelineCommandDto::SetTextStyle {
                style: self.text_style,
            },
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
            Property::TrackGain(index) => self.mixer.get(index)?.command(),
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
        let mut content = column![
            heading(language.pick("Máscara", "Mask")),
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
                .spacing(6)
            ),
            (!matches!(self.source.kind, ClipKind::Nested { .. }))
                .then(|| self.face_mask(language, playhead)),
        ]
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
            content = content.push(self.keyframes(language, playhead, current, true));
        }
        let label = language.pick("Invertir", "Invert");
        content.push(choice(label, mask.inverted, inverted)).into()
    }

    fn is_mask_animated(&self) -> bool {
        self.keyframes_shown(true).next().is_some()
    }

    fn keyframes_shown(&self, of_mask: bool) -> impl Iterator<Item = &KeyframeDto> {
        self.source
            .keyframes
            .iter()
            .filter(move |keyframe| keyframe.property.is_of_mask() == of_mask)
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

    fn animated_rows<const N: usize>(
        &self,
        rows: [(&'static str, Property, std::ops::RangeInclusive<f32>, f32); N],
        playhead: i64,
    ) -> (Element<'_, Message>, Option<KeyframeDto>) {
        let mut content = Column::new().spacing(6);
        let mut current = None;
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
                row![
                    self.diamond(look, here, playhead),
                    control(label, property, range, value, step)
                ]
                .spacing(4)
                .align_y(Center),
            );
        }
        (content.into(), current)
    }

    fn shaping(&self, language: Language) -> Element<'_, Message> {
        let wheel = |label, tone| {
            column![grading::wheel(tone, self.color), text(label).size(11)]
                .spacing(4)
                .align_x(Center)
        };
        let mut content = column![
            heading(language.pick("Tinte por zonas", "Tint by tone")),
            row![
                wheel(language.pick("Sombras", "Shadows"), Tone::Shadows),
                wheel(language.pick("Medios", "Midtones"), Tone::Midtones),
                wheel(language.pick("Luces", "Highlights"), Tone::Highlights),
            ]
            .spacing(8),
            heading(language.pick("Curva", "Curve")),
            grading::curve(self.color),
            text(language.pick(
                "Arrastra los puntos. Con clic derecho vuelven a su sitio.",
                "Drag the points. Right click puts them back.",
            ))
            .size(11)
            .style(style::muted),
            heading(language.pick("LUT (.cube)", "LUT (.cube)")),
        ]
        .spacing(6);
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
        if let Some(value) = &self.text {
            content = content.push(heading(language.pick("Texto", "Text"))).push(
                text_input("", value)
                    .on_input(Message::TextTyped)
                    .on_submit(Message::TextAccepted)
                    .size(14),
            );
        }
        if let ClipKind::Caption { style, .. } = &self.source.kind {
            content = content.push(self.caption_look(language, *style));
        }
        if self.text.is_some() {
            content = content.push(self.design(language));
        }
        let sound = self.is_media && self.track == TrackType::Audio;
        if self.track == TrackType::Video && self.source.kind != ClipKind::Adjustment {
            content = content.push(self.look(language, playhead));
        }
        if sound {
            let mixer = heading(language.pick("Mezcla de pistas (dB)", "Track mixer (dB)"));
            content = content.push(self.sound(language)).push(mixer);
            for (index, track) in self.mixer.iter().enumerate() {
                let gain = Property::TrackGain(index);
                content =
                    content.push(control(&track.name, gain, -40.0..=12.0, track.gain_db, 0.5));
            }
        }
        if self.is_media {
            content = content
                .push(heading(language.pick("Velocidad", "Speed")))
                .push(control("%", Property::Speed, 10.0..=400.0, self.speed, 1.0))
                .push(montage.speed(&self.source, playhead, language));
        }
        let is_adjustment = self.source.kind == ClipKind::Adjustment;
        if is_adjustment || self.is_media && self.track == TrackType::Video {
            let toggle = button(text(language.pick("Medidores", "Scopes")).size(12))
                .padding([4, 8])
                .style(style::toggle(scopes.is_some()))
                .on_press(Message::ScopesToggled);
            content = content.push(self.color(language)).push(toggle);
            if let Some(scopes) = scopes {
                content = content.push(scopes.view(language));
            }
            content = content
                .push(self.shaping(language))
                .push(self.masking(language, playhead));
        }
        if self.track == TrackType::Video {
            content = content.push(self.transition(language));
        }
        content = content.push(montage.label(&self.source, language));
        scrollable(content).height(Fill).into()
    }

    fn look(&self, language: Language, playhead: i64) -> Element<'_, Message> {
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
        let (rows, current) = self.animated_rows(rows, playhead);
        let mut content = column![heading(language.pick("Imagen", "Picture")), rows].spacing(6);
        if matches!(self.source.kind, ClipKind::Asset { .. }) {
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
        if self.keyframes_shown(false).next().is_some() {
            content = content.push(self.keyframes(language, playhead, current, false));
        }
        content.into()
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
        of_mask: bool,
    ) -> Element<'_, Message> {
        let at = playhead - self.source.start_ticks;
        let times = || {
            self.keyframes_shown(of_mask)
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
        let mut content = row![
            text(language.pick("Fotogramas clave", "Keyframes"))
                .size(12)
                .style(style::muted)
                .width(Fill),
            jump("‹", previous),
            jump("›", next),
        ]
        .spacing(6)
        .align_y(Center);
        if let Some(keyframe) = current {
            for (label, curve) in [
                (language.pick("Suave", "Smooth"), Curve::Smooth),
                (language.pick("Lineal", "Linear"), Curve::Linear),
                (language.pick("Fija", "Hold"), Curve::Hold),
            ] {
                content = content.push(
                    button(text(label).size(12))
                        .padding([4, 8])
                        .style(style::toggle(keyframe.curve == curve))
                        .on_press(Message::CurveChosen(curve, of_mask)),
                );
            }
        }
        content.wrap().into()
    }

    pub(crate) fn curves(
        &self,
        curve: Curve,
        of_mask: bool,
        playhead: i64,
    ) -> Vec<TimelineCommandDto> {
        let Some(at) = self.moment(playhead) else {
            return Vec::new();
        };
        let near = |keyframe: &&KeyframeDto| (keyframe.at_ticks - at).abs() * 2 < self.frame_ticks;
        self.keyframes_shown(of_mask)
            .filter(near)
            .map(|keyframe| TimelineCommandDto::SetKeyframe {
                clip: self.clip,
                keyframe: KeyframeDto { curve, ..*keyframe },
            })
            .collect()
    }

    fn design(&self, language: Language) -> Element<'_, Message> {
        let style = self.text_style;
        let swatches =
            |label: &'static str, current: [u8; 3], change: fn(&mut TextStyleDto, [u8; 3])| {
                let colors = SWATCHES.into_iter().fold(row![], |row, color| {
                    let mut next = style;
                    change(&mut next, color);
                    row.push(
                        button(text(if color == current { "✓" } else { " " }).size(11))
                            .width(24)
                            .height(24)
                            .padding([4, 6])
                            .style(move |_, _| style::swatch(color))
                            .on_press(Message::Edit(TimelineCommandDto::SetTextStyle {
                                style: next,
                            })),
                    )
                });
                row![text(label).size(12).width(76), colors.spacing(4)]
                    .spacing(8)
                    .align_y(Center)
            };
        column![
            heading(language.pick("Diseño de todos los textos", "Design of every text")),
            swatches(
                language.pick("Color", "Color"),
                style.fill,
                |style, color| style.fill = color
            ),
            swatches(
                language.pick("Destacado", "Highlight"),
                style.accent,
                |style, color| style.accent = color
            ),
            control(
                language.pick("Tamaño", "Size"),
                Property::TextSize,
                40.0..=250.0,
                style.size * 100.0,
                5.0
            ),
            control(
                language.pick("Altura subt.", "Caption height"),
                Property::CaptionHeight,
                5.0..=95.0,
                (1.0 - style.caption_height) * 100.0,
                1.0
            ),
            button(
                text(language.pick(
                    "Usar este diseño en los vídeos nuevos",
                    "Use this design in new videos",
                ))
                .size(12)
            )
            .style(style::quiet)
            .on_press(Message::SaveBrand),
        ]
        .spacing(6)
        .into()
    }

    pub(crate) const fn text_style(&self) -> TextStyleDto {
        self.text_style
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

    fn sound(&self, language: Language) -> Element<'_, Message> {
        let volume = &self.volume;
        column![
            heading(language.pick("Sonido", "Sound")),
            control("dB", Property::Gain, -40.0..=12.0, volume.gain_db, 0.5),
            control(
                language.pick("Entrada", "Fade in"),
                Property::FadeIn,
                0.0..=5.0,
                seconds(volume.fade_in_ticks),
                0.1
            ),
            control(
                language.pick("Salida", "Fade out"),
                Property::FadeOut,
                0.0..=5.0,
                seconds(volume.fade_out_ticks),
                0.1
            ),
            control(
                language.pick("Al hablar −dB", "Speech −dB"),
                Property::Duck,
                0.0..=30.0,
                volume.duck_db,
                1.0
            ),
            button(
                text(language.pick("Limpiar ruido de la voz", "Remove noise from the voice"))
                    .size(12)
            )
            .padding([4, 8])
            .style(style::toggle(volume.clean_voice))
            .on_press(Message::Edit(TimelineCommandDto::SetVolume {
                clip: self.clip,
                volume: VolumeDto {
                    clean_voice: !volume.clean_voice,
                    ..*volume
                },
            })),
            text(language.pick(
                "Para música: baja sola mientras suena voz en otros clips.",
                "For music: it gets quieter while other clips have speech.",
            ))
            .size(11)
            .style(style::muted),
        ]
        .spacing(6)
        .into()
    }

    fn color(&self, language: Language) -> Element<'_, Message> {
        let color = &self.color;
        column![
            heading(language.pick("Color", "Color")),
            control(
                language.pick("Exposición", "Exposure"),
                Property::Exposure,
                -3.0..=3.0,
                color.exposure,
                0.05
            ),
            control(
                language.pick("Contraste", "Contrast"),
                Property::Contrast,
                0.0..=200.0,
                color.contrast * 100.0,
                1.0
            ),
            control(
                language.pick("Saturación", "Saturation"),
                Property::Saturation,
                0.0..=200.0,
                color.saturation * 100.0,
                1.0
            ),
            control(
                language.pick("Temperatura", "Temperature"),
                Property::Temperature,
                -50.0..=50.0,
                color.temperature * 100.0,
                1.0
            ),
            control(
                language.pick("Sombras", "Shadows"),
                Property::Shadows,
                -200.0..=200.0,
                color.shadows * 100.0,
                5.0
            ),
            control(
                language.pick("Luces", "Highlights"),
                Property::Highlights,
                -200.0..=200.0,
                color.highlights * 100.0,
                5.0
            ),
            control(
                language.pick("Viñeta", "Vignette"),
                Property::Vignette,
                0.0..=100.0,
                color.vignette * 100.0,
                1.0
            ),
            control(
                language.pick("Pixelado", "Pixelation"),
                Property::Pixelate,
                0.0..=100.0,
                color.pixelate * 100.0,
                1.0
            ),
            self.key(language),
        ]
        .spacing(6)
        .into()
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

    fn transition(&self, language: Language) -> Element<'_, Message> {
        let current = self.transition.map(|transition| transition.style);
        let choice = |label, style: Option<TransitionStyle>| {
            let transition = style.map(|style| TransitionDto {
                style,
                duration_ticks: TICKS_PER_SECOND / 2,
            });
            button(text(label).size(12))
                .padding([4, 8])
                .style(style::toggle(current == style))
                .on_press(Message::Edit(TimelineCommandDto::SetTransition {
                    clip: self.clip,
                    transition,
                }))
        };
        let styles = column![
            heading(language.pick("Transición de entrada", "Transition in")),
            row![
                choice(language.pick("Corte", "Cut"), None),
                choice(
                    language.pick("Fundido", "Dissolve"),
                    Some(TransitionStyle::Dissolve)
                ),
            ]
            .spacing(6),
            row![
                choice(
                    language.pick("A negro", "Through black"),
                    Some(TransitionStyle::FadeThroughBlack)
                ),
                choice(
                    language.pick("Deslizar", "Slide"),
                    Some(TransitionStyle::SlideLeft)
                ),
            ]
            .spacing(6),
        ]
        .spacing(6);
        choices(styles).into()
    }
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
    use iced_test::Simulator;

    const FRAME: i64 = TICKS_PER_SECOND / 30;

    fn zooming() -> Inspected {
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
            details: contracts::ClipDetailsDto::default(),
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
            nested: Vec::new(),
        };
        Inspected::new(TrackType::Video, &clip, &timeline)
    }

    fn tall(inspected: &Inspected, playhead: i64) -> Simulator<'_, Message> {
        let size = iced::Size::new(420.0, 2400.0);
        let montage: &Montage = Box::leak(Box::default());
        let view = inspected.view(Language::Spanish, playhead, None, montage);
        Simulator::with_size(iced::Settings::default(), size, view)
    }

    fn pressed(inspected: &Inspected, playhead: i64, label: &str) -> Vec<Message> {
        let mut screen = tall(inspected, playhead);
        screen.click(label).unwrap();
        screen.into_messages().collect()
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
        assert_eq!(inspected.curves(Curve::Hold, true, start).len(), 1);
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
            [Message::CurveChosen(Curve::Hold, false)]
        ));
        assert_eq!(inspected.curves(Curve::Hold, false, start).len(), 1);
        assert!(pressed(&inspected, 0, "◇").is_empty());
    }
}
