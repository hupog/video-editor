use super::{text_style, text_style_from};
use contracts::{
    CountDto, GraphicDto, MotionDto, MotionKindDto, ShapeDto, ShapeKindDto, ShapeOutlineDto,
    TextAlignDto, TextBoxDto, TextShadowDto,
};
use domain::{
    Count, Graphic, Motion, MotionKind, Run, Shape, ShapeKind, ShapeOutline, TextAlign, TextBox,
    TextShadow, TimeCode,
};

pub(crate) const fn align(align: TextAlign) -> TextAlignDto {
    match align {
        TextAlign::Left => TextAlignDto::Left,
        TextAlign::Center => TextAlignDto::Center,
        TextAlign::Right => TextAlignDto::Right,
    }
}

pub(crate) const fn align_from(align: TextAlignDto) -> TextAlign {
    match align {
        TextAlignDto::Left => TextAlign::Left,
        TextAlignDto::Center => TextAlign::Center,
        TextAlignDto::Right => TextAlign::Right,
    }
}

pub(crate) const fn shadow(shadow: TextShadow) -> TextShadowDto {
    TextShadowDto {
        color: shadow.color,
        opacity: shadow.opacity,
        distance: shadow.distance,
        blur: shadow.blur,
        angle: shadow.angle,
    }
}

pub(crate) const fn shadow_from(shadow: TextShadowDto) -> TextShadow {
    TextShadow {
        color: shadow.color,
        opacity: shadow.opacity,
        distance: shadow.distance,
        blur: shadow.blur,
        angle: shadow.angle,
    }
}

pub(crate) const fn backdrop(own: TextBox) -> TextBoxDto {
    TextBoxDto {
        color: own.color,
        opacity: own.opacity,
        padding: own.padding,
        roundness: own.roundness,
    }
}

pub(crate) const fn backdrop_from(own: TextBoxDto) -> TextBox {
    TextBox {
        color: own.color,
        opacity: own.opacity,
        padding: own.padding,
        roundness: own.roundness,
    }
}

const fn motion_kind(kind: MotionKind) -> MotionKindDto {
    match kind {
        MotionKind::Fade => MotionKindDto::Fade,
        MotionKind::SlideLeft => MotionKindDto::SlideLeft,
        MotionKind::SlideRight => MotionKindDto::SlideRight,
        MotionKind::SlideUp => MotionKindDto::SlideUp,
        MotionKind::SlideDown => MotionKindDto::SlideDown,
        MotionKind::Typewriter => MotionKindDto::Typewriter,
        MotionKind::WordByWord => MotionKindDto::WordByWord,
        MotionKind::Pop => MotionKindDto::Pop,
        MotionKind::Zoom => MotionKindDto::Zoom,
    }
}

const fn motion_kind_from(kind: MotionKindDto) -> MotionKind {
    match kind {
        MotionKindDto::Fade => MotionKind::Fade,
        MotionKindDto::SlideLeft => MotionKind::SlideLeft,
        MotionKindDto::SlideRight => MotionKind::SlideRight,
        MotionKindDto::SlideUp => MotionKind::SlideUp,
        MotionKindDto::SlideDown => MotionKind::SlideDown,
        MotionKindDto::Typewriter => MotionKind::Typewriter,
        MotionKindDto::WordByWord => MotionKind::WordByWord,
        MotionKindDto::Pop => MotionKind::Pop,
        MotionKindDto::Zoom => MotionKind::Zoom,
    }
}

fn motion(motion: Motion) -> MotionDto {
    MotionDto {
        kind: motion_kind(motion.kind),
        duration_ticks: motion.duration.ticks(),
    }
}

pub(crate) const fn motion_from(motion: MotionDto) -> Motion {
    Motion {
        kind: motion_kind_from(motion.kind),
        duration: TimeCode::from_ticks(motion.duration_ticks),
    }
}

pub(crate) fn graphic(graphic: &Graphic) -> GraphicDto {
    GraphicDto {
        design: graphic
            .design
            .as_ref()
            .map(|design| Box::new(text_style(design))),
        entrance: graphic.entrance.map(motion),
        exit: graphic.exit.map(motion),
        count: graphic.count.map(|count| CountDto {
            from: count.from,
            to: count.to,
            clock: count.clock,
        }),
        rolls: graphic.rolls,
    }
}

pub(crate) fn graphic_from(graphic: GraphicDto, run: Run) -> Graphic {
    Graphic {
        design: graphic
            .design
            .map(|design| Box::new(text_style_from(*design))),
        entrance: graphic.entrance.map(motion_from),
        exit: graphic.exit.map(motion_from),
        count: graphic.count.map(|count| Count {
            from: count.from,
            to: count.to,
            clock: count.clock,
        }),
        rolls: graphic.rolls,
        run,
    }
}

pub(crate) fn shape(shape: &Shape) -> ShapeDto {
    ShapeDto {
        kind: match shape.kind {
            ShapeKind::Rectangle => ShapeKindDto::Rectangle,
            ShapeKind::Ellipse => ShapeKindDto::Ellipse,
            ShapeKind::Line => ShapeKindDto::Line,
            ShapeKind::Arrow => ShapeKindDto::Arrow,
        },
        width: shape.width,
        height: shape.height,
        roundness: shape.roundness,
        fill: shape.fill,
        outline: shape.outline.map(|outline| ShapeOutlineDto {
            color: outline.color,
            width: outline.width,
        }),
        fills_up: shape.fills_up,
    }
}

pub(crate) fn shape_from(shape: ShapeDto) -> Shape {
    Shape {
        kind: match shape.kind {
            ShapeKindDto::Rectangle => ShapeKind::Rectangle,
            ShapeKindDto::Ellipse => ShapeKind::Ellipse,
            ShapeKindDto::Line => ShapeKind::Line,
            ShapeKindDto::Arrow => ShapeKind::Arrow,
        },
        width: shape.width,
        height: shape.height,
        roundness: shape.roundness,
        fill: shape.fill,
        outline: shape.outline.map(|outline| ShapeOutline {
            color: outline.color,
            width: outline.width,
        }),
        fills_up: shape.fills_up,
    }
}
