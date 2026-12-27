use super::{ClipType, Level, ToolOption};

const TEXT: &[ClipType] = &[ClipType::Title, ClipType::Caption];

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "timeline.brand",
        Level::Creator,
        ClipType::NONE,
        ("Marca del vídeo", "Video branding"),
        (
            "Pone o quita el logo, la entrada, el cierre y el diseño de textos de tu marca.",
            "Adds or removes the logo, intro, outro and text design of your brand.",
        ),
    ),
    ToolOption::new(
        "title.brand-template",
        Level::Creator,
        TEXT,
        ("Plantilla de marca", "Brand template"),
        (
            "Da a todos los textos una plantilla de tu kit de marca.",
            "Gives every text a template of your brand kit.",
        ),
    ),
    ToolOption::new(
        "title.font",
        Level::Basic,
        TEXT,
        ("Tipo de letra", "Font"),
        (
            "Cambia la letra de todos los textos por una de tu kit de marca.",
            "Changes the font of every text to one of your brand kit.",
        ),
    ),
];
