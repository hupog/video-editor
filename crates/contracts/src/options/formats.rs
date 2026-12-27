use super::{ClipType, Level, ToolOption};

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "timeline.canvas",
        Level::Cinema,
        ClipType::NONE,
        ("Lienzo y fotogramas", "Canvas and frame rate"),
        (
            "Cambia el tamaño de la imagen a cualquier medida, como 2.39:1, y los fotogramas por segundo del proyecto.",
            "Changes the picture to any size, such as 2.39:1, and the frame rate of the project.",
        ),
    ),
    ToolOption::new(
        "timeline.import-edit",
        Level::Cinema,
        ClipType::NONE,
        ("Traer un montaje", "Bring an edit"),
        (
            "Abre un montaje hecho en DaVinci Resolve, Final Cut o Premiere y dice qué no se ha podido traer.",
            "Opens an edit made in DaVinci Resolve, Final Cut or Premiere and tells what could not be brought.",
        ),
    ),
    ToolOption::new(
        "export.format",
        Level::Cinema,
        ClipType::NONE,
        ("Tipo de archivo", "File type"),
        (
            "Exporta en H.265, ProRes o DNxHR, también en HDR, solo el sonido, o imágenes sueltas.",
            "Exports as H.265, ProRes or DNxHR, in HDR too, only the sound, or single pictures.",
        ),
    ),
    ToolOption::new(
        "export.quality",
        Level::Creator,
        ClipType::NONE,
        ("Calidad de la exportación", "Export quality"),
        (
            "Elige el tamaño hasta 4K, los fotogramas por segundo, la calidad y el sonido del archivo.",
            "Chooses the size up to 4K, the frame rate, the quality and the sound of the file.",
        ),
    ),
    ToolOption::new(
        "export.range",
        Level::Creator,
        ClipType::NONE,
        ("Exportar una parte", "Export a part"),
        (
            "Exporta solo lo que hay entre dos puntos del montaje.",
            "Exports only what is between two points of the edit.",
        ),
    ),
    ToolOption::new(
        "export.edit",
        Level::Cinema,
        ClipType::NONE,
        ("Llevar a otro editor", "Send to another editor"),
        (
            "Guarda los cortes en FCPXML o EDL para seguir en DaVinci Resolve, Final Cut o Premiere.",
            "Saves the cuts as FCPXML or EDL to continue in DaVinci Resolve, Final Cut or Premiere.",
        ),
    ),
];
