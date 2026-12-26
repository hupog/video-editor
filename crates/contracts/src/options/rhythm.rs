use super::{ClipType, Level, ToolOption};

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "edit.cut-on-beat",
        Level::Creator,
        &[ClipType::Video, ClipType::Nested],
        ("Ajustar cortes al ritmo", "Cut on the beat"),
        (
            "Mueve los cortes cercanos a un golpe de la música hasta ese golpe, sin dejar huecos.",
            "Moves the cuts that are close to a beat of the music to that beat, leaving no gaps.",
        ),
    ),
    ToolOption::new(
        "edit.remove-pauses",
        Level::Creator,
        &[ClipType::Video, ClipType::Sound],
        (
            "Quitar muletillas y silencios",
            "Remove filler words and silences",
        ),
        (
            "Busca muletillas y silencios largos en lo que se dice y los quita cerrando el hueco.",
            "Finds filler words and long silences in the speech and removes them closing the gap.",
        ),
    ),
];
