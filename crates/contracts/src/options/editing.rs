use super::{ClipType, Level, ToolOption};

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "clip.paste-attributes",
        Level::Shared,
        ClipType::ANY,
        ("Pegar ajustes", "Paste settings"),
        (
            "Pasa a otros clips los ajustes que elijas del clip copiado.",
            "Gives other clips the settings that you choose from the copied clip.",
        ),
    ),
    ToolOption::new(
        "clip.clear-attributes",
        Level::Shared,
        ClipType::ANY,
        ("Quitar ajustes", "Remove settings"),
        (
            "Devuelve a su valor normal los ajustes que elijas.",
            "Puts the settings that you choose back to normal.",
        ),
    ),
    ToolOption::new(
        "clip.group",
        Level::Shared,
        ClipType::ANY,
        ("Agrupar", "Group"),
        (
            "Une clips para elegirlos y moverlos juntos.",
            "Joins clips so that they are chosen and moved together.",
        ),
    ),
    ToolOption::new(
        "clip.name",
        Level::Cinema,
        ClipType::ANY,
        ("Nombre del clip", "Clip name"),
        (
            "Da al clip un nombre propio en la línea de tiempo.",
            "Gives the clip its own name in the timeline.",
        ),
    ),
    ToolOption::new(
        "clip.tint",
        Level::Cinema,
        ClipType::ANY,
        ("Color del clip", "Clip color"),
        (
            "Pinta el clip en la línea de tiempo para reconocerlo.",
            "Paints the clip in the timeline to recognize it.",
        ),
    ),
    ToolOption::new(
        "edit.close-all-gaps",
        Level::Shared,
        ClipType::NONE,
        ("Cerrar todos los huecos", "Close every gap"),
        (
            "Junta los clips de una pista o de todo el montaje.",
            "Joins the clips of a track or of the whole edit.",
        ),
    ),
    ToolOption::new(
        "edit.lift",
        Level::Cinema,
        ClipType::NONE,
        ("Levantar", "Lift"),
        (
            "Quita lo que hay entre las marcas y deja el hueco.",
            "Removes what is between the marks and leaves the gap.",
        ),
    ),
    ToolOption::new(
        "edit.extract",
        Level::Cinema,
        ClipType::NONE,
        ("Extraer", "Extract"),
        (
            "Quita lo que hay entre las marcas y cierra el hueco.",
            "Removes what is between the marks and closes the gap.",
        ),
    ),
    ToolOption::new(
        "edit.three-point",
        Level::Cinema,
        ClipType::NONE,
        ("Edición en tres puntos", "Three-point editing"),
        (
            "Coloca un tramo con marcas en el origen y en el montaje.",
            "Places a range using marks in the source and in the edit.",
        ),
    ),
    ToolOption::new(
        "edit.replace",
        Level::Shared,
        &[ClipType::Video, ClipType::Sound, ClipType::Nested],
        ("Sustituir el clip", "Replace the clip"),
        (
            "Cambia el medio y conserva el sitio, la duración y los ajustes.",
            "Changes the media and keeps the place, the length and the settings.",
        ),
    ),
    ToolOption::new(
        "edit.match-frame",
        Level::Cinema,
        &[ClipType::Video, ClipType::Sound],
        ("Buscar en el origen", "Find in the source"),
        (
            "Abre el medio original en el mismo fotograma.",
            "Opens the original media at the same frame.",
        ),
    ),
    ToolOption::new(
        "edit.find-use",
        Level::Cinema,
        ClipType::NONE,
        ("Buscar en el montaje", "Find in the edit"),
        (
            "Lleva el cursor a donde se usa este fotograma del origen.",
            "Takes the playhead to where this frame of the source is used.",
        ),
    ),
    ToolOption::new(
        "edit.scenes",
        Level::Shared,
        &[ClipType::Video, ClipType::Sound],
        ("Cortar por escenas", "Cut by scenes"),
        (
            "Corta el clip en cada cambio de plano de la grabación.",
            "Cuts the clip at every change of shot of the recording.",
        ),
    ),
    ToolOption::new(
        "speed.freeze",
        Level::Shared,
        &[ClipType::Video, ClipType::Nested],
        ("Congelar imagen", "Freeze frame"),
        (
            "Mantiene quieta la imagen del cursor durante el tiempo que elijas.",
            "Holds the picture at the playhead for as long as you choose.",
        ),
    ),
    ToolOption::new(
        "speed.backwards",
        Level::Shared,
        ClipType::PLAYED,
        ("Reproducir al revés", "Play backwards"),
        (
            "Reproduce la imagen y el sonido de atrás adelante.",
            "Plays picture and sound from end to start.",
        ),
    ),
    ToolOption::new(
        "speed.ramp",
        Level::Shared,
        ClipType::PLAYED,
        ("Velocidad variable", "Speed ramp"),
        (
            "Acelera o frena a lo largo del clip con puntos de velocidad.",
            "Speeds up or slows down along the clip with speed points.",
        ),
    ),
    ToolOption::new(
        "speed.fit",
        Level::Cinema,
        ClipType::PLAYED,
        ("Ajustar a una duración", "Fit to a length"),
        (
            "Cambia la velocidad para que el clip dure lo que escribas.",
            "Changes the speed so that the clip lasts what you write.",
        ),
    ),
    ToolOption::new(
        "speed.keep-pitch",
        Level::Shared,
        ClipType::PLAYED,
        ("Conservar el tono de voz", "Keep the pitch of the voice"),
        (
            "La voz no suena más aguda ni más grave al cambiar la velocidad.",
            "The voice does not sound higher or lower when the speed changes.",
        ),
    ),
    ToolOption::new(
        "timeline.marks",
        Level::Cinema,
        ClipType::NONE,
        ("Marcas de entrada y salida", "In and out marks"),
        (
            "Señalan un tramo del montaje para trabajar solo en él.",
            "Point out a range of the edit to work only on it.",
        ),
    ),
    ToolOption::new(
        "timeline.marker-list",
        Level::Shared,
        ClipType::NONE,
        ("Lista de marcadores", "List of markers"),
        (
            "Muestra los marcadores con nombre, color y nota, y salta a ellos.",
            "Shows the markers with name, color and note, and jumps to them.",
        ),
    ),
    ToolOption::new(
        "timeline.versions",
        Level::Shared,
        ClipType::NONE,
        ("Versiones del montaje", "Versions of the edit"),
        (
            "Guarda el montaje con un nombre y vuelve a él cuando quieras.",
            "Saves the edit with a name and goes back to it whenever you want.",
        ),
    ),
    ToolOption::new(
        "timeline.limit-change",
        Level::Shared,
        ClipType::ANY,
        ("Cambio de la IA solo aquí", "AI change only here"),
        (
            "La IA cambia solo los clips elegidos o el tramo marcado.",
            "The AI changes only the chosen clips or the marked range.",
        ),
    ),
];
