use super::{ClipType, Level, ToolOption};

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "export.platform",
        Level::Creator,
        ClipType::NONE,
        ("Ajustar a una plataforma", "Set up for a platform"),
        (
            "Exporta con el formato, la calidad y el volumen que pide la plataforma y avisa si el vídeo es demasiado largo.",
            "Exports with the format, quality and loudness the platform asks for and tells you if the video is too long.",
        ),
    ),
    ToolOption::new(
        "export.rating",
        Level::Shared,
        ClipType::NONE,
        ("Valorar el resultado", "Rate the result"),
        (
            "Dice a la IA si un vídeo exportado sirve de ejemplo para los siguientes.",
            "Tells the assistant whether an exported video is a good example for the next ones.",
        ),
    ),
    ToolOption::new(
        "export.post",
        Level::Creator,
        ClipType::NONE,
        ("Texto para publicar", "Text to publish"),
        (
            "Escribe con IA el título, la descripción y los hashtags, que puedes editar y copiar.",
            "Writes the title, the description and the hashtags with AI, for you to edit and copy.",
        ),
    ),
];
