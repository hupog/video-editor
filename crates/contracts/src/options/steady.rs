use super::{ClipType, Level, ToolOption};

pub(super) const OPTIONS: &[ToolOption] = &[ToolOption::new(
    "effect.stabilise",
    Level::Shared,
    &[ClipType::Video],
    ("Estabilizar", "Stabilise"),
    (
        "Quita el temblor de la cámara y acerca la imagen lo justo para tapar los bordes.",
        "Removes the shake of the camera and zooms in just enough to hide the borders.",
    ),
)];
