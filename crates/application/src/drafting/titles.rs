use super::Drafting;
use super::options::Action;
use contracts::{MotionKindDto, ReadyGraphicDto};
use domain::{
    Clip, Content, EditCommand, Graphic, Motion, MotionKind, ShapeOutline, TextAlign, TextBox,
    TextShadow, TextStyle, TimeCode, TrackKind,
};
use schemars::JsonSchema;
use serde::Deserialize;

const NO_COLOR: &str = "none";
const OUTLINE: f32 = 0.09;
const SHAPE_OUTLINE: f32 = 0.01;

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Move {
    None,
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Typewriter,
    WordByWord,
    Pop,
    Zoom,
}

impl Move {
    const fn motion(self) -> Option<Motion> {
        let (kind, own) = match self {
            Self::None => return None,
            Self::Fade => (MotionKind::Fade, MotionKindDto::Fade),
            Self::SlideLeft => (MotionKind::SlideLeft, MotionKindDto::SlideLeft),
            Self::SlideRight => (MotionKind::SlideRight, MotionKindDto::SlideRight),
            Self::SlideUp => (MotionKind::SlideUp, MotionKindDto::SlideUp),
            Self::SlideDown => (MotionKind::SlideDown, MotionKindDto::SlideDown),
            Self::Typewriter => (MotionKind::Typewriter, MotionKindDto::Typewriter),
            Self::WordByWord => (MotionKind::WordByWord, MotionKindDto::WordByWord),
            Self::Pop => (MotionKind::Pop, MotionKindDto::Pop),
            Self::Zoom => (MotionKind::Zoom, MotionKindDto::Zoom),
        };
        Some(Motion {
            kind,
            duration: TimeCode::from_ticks(own.usual_ticks()),
        })
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetTextDesign {
    #[schemars(
        description = "Titles, shapes (x1) or captions (s1) to change alone. Omit for every text."
    )]
    #[serde(default)]
    refs: Vec<String>,
    #[schemars(
        description = "Colors are #RRGGBB, the name of a brand color or none. For a shape, its fill."
    )]
    #[serde(default)]
    text_color: Option<String>,
    #[schemars(description = "Of the spoken word in karaoke captions.")]
    #[serde(default)]
    highlight_color: Option<String>,
    #[serde(default)]
    outline_color: Option<String>,
    #[serde(default)]
    background_color: Option<String>,
    #[serde(default)]
    shadow: Option<bool>,
    #[schemars(description = "From 40 to 250, 100 is normal.")]
    #[serde(default)]
    size_percent: Option<u16>,
    #[schemars(description = "5 is the bottom, 95 the top.")]
    #[serde(default)]
    caption_height_percent: Option<u16>,
    #[schemars(description = "Name of a brand font, or default.")]
    #[serde(default)]
    font: Option<String>,
    #[serde(default)]
    align: Option<Align>,
    #[serde(default)]
    line_spacing_percent: Option<u16>,
    #[schemars(description = "Without refs, only for captions.")]
    #[serde(default)]
    entrance: Option<Move>,
    #[serde(default)]
    exit: Option<Move>,
    #[schemars(description = "Longest caption line, 8 or more.")]
    #[serde(default)]
    line_letters: Option<u8>,
}

impl SetTextDesign {
    const fn changes_look(&self) -> bool {
        self.text_color.is_some()
            || self.highlight_color.is_some()
            || self.outline_color.is_some()
            || self.background_color.is_some()
            || self.shadow.is_some()
            || self.size_percent.is_some()
            || self.caption_height_percent.is_some()
            || self.font.is_some()
            || self.align.is_some()
            || self.line_spacing_percent.is_some()
    }

    fn moved(&self, graphic: &Graphic) -> Graphic {
        let changed = |own: Option<Move>, before: Option<Motion>| match own {
            Some(own) => own.motion(),
            None => before,
        };
        Graphic {
            entrance: changed(self.entrance, graphic.entrance),
            exit: changed(self.exit, graphic.exit),
            ..graphic.clone()
        }
    }
}

pub(super) fn ready(action: Action, text: &str) -> Result<ReadyGraphicDto, String> {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    match action {
        Action::AddLowerThird => Ok(ReadyGraphicDto::LowerThird {
            name: first.into(),
            role: rest.into(),
        }),
        Action::AddCredits => Ok(ReadyGraphicDto::Credits { text: text.into() }),
        Action::AddProgressBar => Ok(ReadyGraphicDto::ProgressBar),
        _ => {
            let numbers: Vec<_> = text
                .split_whitespace()
                .filter_map(|word| word.parse().ok())
                .collect();
            match numbers[..] {
                [from, to] => Ok(ReadyGraphicDto::Counter { from, to }),
                _ => Err("send the first and the last number in text, such as 5 1".into()),
            }
        }
    }
}

impl Drafting {
    fn optional_color(&self, text: &str) -> Result<Option<[u8; 3]>, String> {
        if text.trim().eq_ignore_ascii_case(NO_COLOR) {
            return Ok(None);
        }
        self.color(text).map(Some)
    }

    fn restyled(&self, request: &SetTextDesign, base: &TextStyle) -> Result<TextStyle, String> {
        let mut style = base.clone();
        if let Some(text) = &request.text_color {
            style.fill = self.color(text)?;
        }
        if let Some(text) = &request.highlight_color {
            style.accent = self.color(text)?;
        }
        if let Some(text) = &request.outline_color {
            let color = self.optional_color(text)?;
            style.outline_width = if color.is_some() { OUTLINE } else { 0.0 };
            style.outline = color.unwrap_or(style.outline);
        }
        if let Some(text) = &request.background_color {
            let color = self.optional_color(text)?;
            style.background = color.map(|color| TextBox {
                color,
                opacity: 0.8,
                padding: 0.35,
                roundness: 0.3,
            });
        }
        if let Some(shadow) = request.shadow {
            style.shadow = shadow.then_some(TextShadow {
                color: [0; 3],
                opacity: 0.6,
                distance: 0.08,
                blur: 0.12,
                angle: 45.0,
            });
        }
        if let Some(size) = request.size_percent {
            style.size = f32::from(size) / 100.0;
        }
        if let Some(height) = request.caption_height_percent {
            style.caption_height = 1.0 - f32::from(height) / 100.0;
        }
        if let Some(name) = &request.font {
            style.font = self.font(name)?;
        }
        if let Some(align) = request.align {
            style.align = match align {
                Align::Left => TextAlign::Left,
                Align::Center => TextAlign::Center,
                Align::Right => TextAlign::Right,
            };
        }
        if let Some(spacing) = request.line_spacing_percent {
            style.line_spacing = f32::from(spacing) / 100.0;
        }
        Ok(style)
    }

    fn drawn(&self, name: &str) -> Result<Clip, String> {
        let caption = name
            .strip_prefix('s')
            .and_then(|number| number.parse::<usize>().ok())
            .and_then(|number| self.caption_refs.get(number.checked_sub(1)?))
            .and_then(|id| self.timeline.clip(*id));
        caption.map_or_else(|| self.target(name), |(_, clip)| Ok(clip.clone()))
    }

    fn restyle_one(&mut self, request: &SetTextDesign, name: &str) -> Result<(), String> {
        let clip = self.drawn(name)?;
        let mut graphic = request.moved(&clip.graphic);
        let mut commands = Vec::new();
        if let Content::Shape { shape } = &clip.content {
            let mut shape = shape.clone();
            if let Some(text) = &request.text_color {
                shape.fill = self.optional_color(text)?;
            }
            if let Some(text) = &request.outline_color {
                shape.outline = self.optional_color(text)?.map(|color| ShapeOutline {
                    color,
                    width: SHAPE_OUTLINE,
                });
            }
            commands.push(EditCommand::SetShape {
                clip: clip.id,
                shape,
            });
        } else if request.changes_look() {
            let usual = self.timeline.text_style();
            let base = graphic.design.as_deref().unwrap_or(usual);
            graphic.design = Some(Box::new(self.restyled(request, base)?));
        }
        commands.push(EditCommand::SetGraphic {
            clip: clip.id,
            graphic,
        });
        self.edit(commands)
    }

    pub(super) fn set_text_design(&mut self, request: &SetTextDesign) -> Result<String, String> {
        self.atomically(|draft| {
            for name in &request.refs {
                draft.restyle_one(request, name)?;
            }
            if let Some(letters) = request.line_letters {
                draft.request(contracts::TimelineCommandDto::FitCaptions {
                    line_letters: Some(letters),
                    lines: draft.timeline.text_style().caption_lines,
                })?;
            }
            if !request.refs.is_empty() {
                return Ok(());
            }
            let style = draft.restyled(request, draft.timeline.text_style())?;
            let mut commands = vec![EditCommand::SetTextStyle { style }];
            if request.entrance.is_some() || request.exit.is_some() {
                let captions = draft
                    .timeline
                    .clips()
                    .filter(|(track, _)| track.kind == TrackKind::Caption && !track.state.locked);
                commands.extend(captions.map(|(_, clip)| EditCommand::SetGraphic {
                    clip: clip.id,
                    graphic: request.moved(&clip.graphic),
                }));
            }
            draft.edit(commands)
        })?;
        Ok("ok".into())
    }
}
