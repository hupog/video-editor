use super::{ClipType, Level, ToolOption};

const NESTED: &[ClipType] = &[ClipType::Nested];
const VIDEO: &[ClipType] = &[ClipType::Video];
const SOUND: &[ClipType] = &[ClipType::Sound];
const CAPTION: &[ClipType] = &[ClipType::Caption];
const TEXT: &[ClipType] = &[ClipType::Title, ClipType::Caption];
const MASKED: &[ClipType] = &[ClipType::Video, ClipType::Adjustment];
const MASKABLE: &[ClipType] = &[
    ClipType::Video,
    ClipType::Adjustment,
    ClipType::Nested,
    ClipType::Shape,
];
const PICTURED: &[ClipType] = &[
    ClipType::Video,
    ClipType::Title,
    ClipType::Adjustment,
    ClipType::Nested,
    ClipType::Shape,
];

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "clip.cut",
        Level::Basic,
        ClipType::ANY,
        ("Cortar", "Cut"),
        (
            "Quita los clips elegidos y los guarda para pegarlos.",
            "Removes the chosen clips and keeps them to paste.",
        ),
    ),
    ToolOption::new(
        "clip.copy",
        Level::Basic,
        ClipType::ANY,
        ("Copiar", "Copy"),
        (
            "Guarda los clips elegidos para pegarlos.",
            "Keeps the chosen clips to paste.",
        ),
    ),
    ToolOption::new(
        "clip.paste",
        Level::Basic,
        ClipType::NONE,
        ("Pegar", "Paste"),
        (
            "Pone lo copiado encima de lo que haya en ese punto.",
            "Puts what was copied over what is at that point.",
        ),
    ),
    ToolOption::new(
        "clip.paste-insert",
        Level::Basic,
        ClipType::NONE,
        ("Pegar desplazando", "Paste and push"),
        (
            "Pone lo copiado y mueve el resto hacia la derecha.",
            "Puts what was copied and moves the rest to the right.",
        ),
    ),
    ToolOption::new(
        "clip.duplicate",
        Level::Basic,
        ClipType::ANY,
        ("Duplicar", "Duplicate"),
        (
            "Repite los clips elegidos justo después.",
            "Repeats the chosen clips right after them.",
        ),
    ),
    ToolOption::new(
        "clip.delete",
        Level::Basic,
        ClipType::ANY,
        ("Borrar", "Delete"),
        (
            "Quita los clips elegidos y deja el hueco.",
            "Removes the chosen clips and leaves the gap.",
        ),
    ),
    ToolOption::new(
        "clip.ripple-delete",
        Level::Basic,
        ClipType::ANY,
        ("Borrar y cerrar el hueco", "Ripple delete"),
        (
            "Quita los clips elegidos y acerca los siguientes.",
            "Removes the chosen clips and closes the gap.",
        ),
    ),
    ToolOption::new(
        "clip.disable",
        Level::Shared,
        ClipType::ANY,
        ("Activar o desactivar", "Enable or disable"),
        (
            "Oculta y silencia un clip sin borrarlo.",
            "Hides and mutes a clip without deleting it.",
        ),
    ),
    ToolOption::new(
        "clip.link",
        Level::Shared,
        ClipType::ANY,
        ("Vincular o separar", "Link or unlink"),
        (
            "Une o separa el vídeo y su audio.",
            "Joins or separates a video and its sound.",
        ),
    ),
    ToolOption::new(
        "clip.nest",
        Level::Cinema,
        ClipType::ANY,
        ("Anidar", "Nest"),
        (
            "Mete los clips elegidos dentro de uno solo.",
            "Puts the chosen clips inside a single one.",
        ),
    ),
    ToolOption::new(
        "clip.open-nested",
        Level::Cinema,
        NESTED,
        ("Abrir lo anidado", "Open nested clip"),
        (
            "Enseña los clips que hay dentro para editarlos.",
            "Shows the clips inside so they can be edited.",
        ),
    ),
    ToolOption::new(
        "clip.unnest",
        Level::Cinema,
        NESTED,
        ("Desanidar", "Unnest"),
        (
            "Devuelve los clips de dentro a la línea de tiempo.",
            "Puts the clips inside back in the timeline.",
        ),
    ),
    ToolOption::new(
        "clip.position",
        Level::Basic,
        ClipType::PICTURE,
        ("Posición", "Position"),
        (
            "Mueve la imagen a los lados o en altura.",
            "Moves the picture sideways or up and down.",
        ),
    ),
    ToolOption::new(
        "clip.scale",
        Level::Basic,
        ClipType::PICTURE,
        ("Escala", "Scale"),
        (
            "Agranda o reduce la imagen.",
            "Makes the picture bigger or smaller.",
        ),
    ),
    ToolOption::new(
        "clip.rotation",
        Level::Shared,
        ClipType::PICTURE,
        ("Rotación", "Rotation"),
        ("Gira la imagen.", "Turns the picture."),
    ),
    ToolOption::new(
        "clip.opacity",
        Level::Shared,
        ClipType::PICTURE,
        ("Opacidad", "Opacity"),
        (
            "Hace la imagen más o menos transparente.",
            "Makes the picture more or less transparent.",
        ),
    ),
    ToolOption::new(
        "clip.keyframes",
        Level::Shared,
        ClipType::PICTURE,
        ("Fotogramas clave", "Keyframes"),
        (
            "Cambia la posición, el tamaño o la opacidad con el tiempo.",
            "Changes position, size or opacity over time.",
        ),
    ),
    ToolOption::new(
        "clip.follow-face",
        Level::Creator,
        VIDEO,
        ("Seguir la cara", "Follow the face"),
        (
            "Mantiene a la persona dentro del encuadre.",
            "Keeps the person inside the frame.",
        ),
    ),
    ToolOption::new(
        "edit.split",
        Level::Basic,
        ClipType::ANY,
        ("Dividir", "Split"),
        (
            "Parte el clip en dos en ese punto.",
            "Cuts the clip in two at that point.",
        ),
    ),
    ToolOption::new(
        "edit.trim-start",
        Level::Basic,
        ClipType::ANY,
        ("Quitar lo anterior", "Trim start"),
        (
            "Quita la parte del clip que hay antes de ese punto.",
            "Removes the part of the clip before that point.",
        ),
    ),
    ToolOption::new(
        "edit.trim-end",
        Level::Basic,
        ClipType::ANY,
        ("Quitar lo posterior", "Trim end"),
        (
            "Quita la parte del clip que hay después de ese punto.",
            "Removes the part of the clip after that point.",
        ),
    ),
    ToolOption::new(
        "edit.split-all",
        Level::Shared,
        ClipType::NONE,
        ("Dividir todas las pistas", "Split all tracks"),
        (
            "Parte todos los clips que pasan por ese punto.",
            "Cuts every clip that crosses that point.",
        ),
    ),
    ToolOption::new(
        "edit.close-gap",
        Level::Basic,
        ClipType::NONE,
        ("Cerrar el hueco", "Close gap"),
        (
            "Acerca los clips siguientes hasta el anterior.",
            "Moves the next clips next to the previous one.",
        ),
    ),
    ToolOption::new(
        "edit.select-from",
        Level::Shared,
        ClipType::NONE,
        ("Elegir todo desde aquí", "Select all from here"),
        (
            "Elige todos los clips que quedan a la derecha.",
            "Chooses every clip to the right.",
        ),
    ),
    ToolOption::new(
        "edit.select-tool",
        Level::Basic,
        ClipType::NONE,
        ("Selección", "Select"),
        (
            "Elige y mueve clips con el ratón.",
            "Chooses and moves clips with the mouse.",
        ),
    ),
    ToolOption::new(
        "edit.blade",
        Level::Basic,
        ClipType::NONE,
        ("Cuchilla", "Blade"),
        (
            "Parte los clips donde se hace clic.",
            "Cuts clips where you click.",
        ),
    ),
    ToolOption::new(
        "edit.snap",
        Level::Basic,
        ClipType::NONE,
        ("Imán", "Snap"),
        (
            "Pega los clips a los bordes cercanos al moverlos.",
            "Sticks clips to nearby edges while they move.",
        ),
    ),
    ToolOption::new(
        "edit.undo",
        Level::Basic,
        ClipType::NONE,
        ("Deshacer", "Undo"),
        (
            "Vuelve al estado anterior.",
            "Goes back to the previous state.",
        ),
    ),
    ToolOption::new(
        "edit.redo",
        Level::Basic,
        ClipType::NONE,
        ("Rehacer", "Redo"),
        (
            "Recupera lo que se ha deshecho.",
            "Brings back what was undone.",
        ),
    ),
    ToolOption::new(
        "speed.constant",
        Level::Basic,
        ClipType::PLAYED,
        ("Velocidad", "Speed"),
        (
            "Hace que el clip vaya más rápido o más lento.",
            "Makes the clip go faster or slower.",
        ),
    ),
    ToolOption::new(
        "effect.mask",
        Level::Cinema,
        MASKABLE,
        ("Máscara", "Mask"),
        (
            "Limita el clip a un rectángulo o una elipse.",
            "Limits the clip to a rectangle or an ellipse.",
        ),
    ),
    ToolOption::new(
        "effect.mask-face",
        Level::Creator,
        MASKED,
        ("Máscara que sigue la cara", "Mask that follows the face"),
        (
            "Mueve la máscara con la cara de la persona.",
            "Moves the mask with the face of the person.",
        ),
    ),
    ToolOption::new(
        "effect.vignette",
        Level::Shared,
        ClipType::GRADED,
        ("Viñeta", "Vignette"),
        (
            "Oscurece los bordes de la imagen.",
            "Darkens the edges of the picture.",
        ),
    ),
    ToolOption::new(
        "effect.pixelate",
        Level::Creator,
        ClipType::GRADED,
        ("Pixelado", "Pixelation"),
        (
            "Tapa la imagen con cuadros grandes.",
            "Hides the picture with big squares.",
        ),
    ),
    ToolOption::new(
        "effect.chroma",
        Level::Shared,
        ClipType::GRADED,
        ("Quitar fondo de color", "Remove a colored background"),
        (
            "Hace transparente un fondo verde o azul.",
            "Makes a green or blue background transparent.",
        ),
    ),
    ToolOption::new(
        "transition.start",
        Level::Basic,
        PICTURED,
        ("Transición de entrada", "Transition in"),
        (
            "Suaviza el paso desde el clip anterior.",
            "Softens the change from the previous clip.",
        ),
    ),
    ToolOption::new(
        "color.exposure",
        Level::Basic,
        ClipType::GRADED,
        ("Exposición", "Exposure"),
        (
            "Aclara u oscurece la imagen.",
            "Makes the picture lighter or darker.",
        ),
    ),
    ToolOption::new(
        "color.contrast",
        Level::Basic,
        ClipType::GRADED,
        ("Contraste", "Contrast"),
        (
            "Separa más o menos lo claro y lo oscuro.",
            "Sets the distance between light and dark.",
        ),
    ),
    ToolOption::new(
        "color.saturation",
        Level::Basic,
        ClipType::GRADED,
        ("Saturación", "Saturation"),
        (
            "Da más o menos fuerza a los colores.",
            "Makes colors stronger or weaker.",
        ),
    ),
    ToolOption::new(
        "color.temperature",
        Level::Shared,
        ClipType::GRADED,
        ("Temperatura", "Temperature"),
        (
            "Hace la imagen más fría o más cálida.",
            "Makes the picture cooler or warmer.",
        ),
    ),
    ToolOption::new(
        "color.tones",
        Level::Shared,
        ClipType::GRADED,
        ("Sombras y luces", "Shadows and highlights"),
        (
            "Aclara u oscurece por separado lo oscuro y lo claro.",
            "Changes the dark and the light parts separately.",
        ),
    ),
    ToolOption::new(
        "color.scopes",
        Level::Cinema,
        ClipType::GRADED,
        ("Medidores", "Scopes"),
        (
            "Enseña cómo se reparten la luz y el color.",
            "Shows how light and color are spread.",
        ),
    ),
    ToolOption::new(
        "color.wheels",
        Level::Cinema,
        ClipType::GRADED,
        ("Tinte por zonas", "Tint by tone"),
        (
            "Da un color distinto a sombras, medios y luces.",
            "Gives shadows, midtones and highlights their own tint.",
        ),
    ),
    ToolOption::new(
        "color.curve",
        Level::Cinema,
        ClipType::GRADED,
        ("Curva", "Curve"),
        (
            "Ajusta el brillo de cada zona, de lo oscuro a lo claro.",
            "Adjusts brightness from the darkest to the lightest part.",
        ),
    ),
    ToolOption::new(
        "color.lut",
        Level::Cinema,
        ClipType::GRADED,
        ("LUT", "LUT"),
        (
            "Aplica un estilo de color desde un archivo .cube.",
            "Applies a color style from a .cube file.",
        ),
    ),
    ToolOption::new(
        "sound.gain",
        Level::Basic,
        SOUND,
        ("Volumen", "Volume"),
        (
            "Sube o baja el sonido del clip.",
            "Makes the clip louder or quieter.",
        ),
    ),
    ToolOption::new(
        "sound.fades",
        Level::Basic,
        SOUND,
        ("Entrada y salida del sonido", "Sound fades"),
        (
            "Hace que el sonido empiece o termine poco a poco.",
            "Makes the sound start or end gradually.",
        ),
    ),
    ToolOption::new(
        "sound.duck",
        Level::Creator,
        SOUND,
        ("Bajar la música al hablar", "Lower music under speech"),
        (
            "Baja el clip mientras suena voz en otros.",
            "Lowers the clip while other clips have speech.",
        ),
    ),
    ToolOption::new(
        "sound.clean-voice",
        Level::Shared,
        SOUND,
        ("Limpiar ruido de la voz", "Remove noise from the voice"),
        (
            "Quita el ruido de fondo de una voz.",
            "Removes the background noise of a voice.",
        ),
    ),
    ToolOption::new(
        "sound.mixer",
        Level::Shared,
        SOUND,
        ("Mezcla de pistas", "Track mixer"),
        (
            "Ajusta el volumen de cada pista de audio.",
            "Sets the volume of each audio track.",
        ),
    ),
    ToolOption::new(
        "title.add",
        Level::Basic,
        ClipType::NONE,
        ("Añadir título", "Add title"),
        ("Pone un texto en la imagen.", "Puts a text on the picture."),
    ),
    ToolOption::new(
        "title.text",
        Level::Basic,
        TEXT,
        ("Texto", "Text"),
        (
            "Cambia lo que dice un título o un subtítulo.",
            "Changes what a title or caption says.",
        ),
    ),
    ToolOption::new(
        "title.design",
        Level::Basic,
        TEXT,
        ("Diseño de los textos", "Text design"),
        (
            "Cambia color, tamaño y altura de todos los textos.",
            "Changes color, size and height of every text.",
        ),
    ),
    ToolOption::new(
        "title.caption-style",
        Level::Creator,
        CAPTION,
        ("Estilo de los subtítulos", "Caption style"),
        (
            "Enseña los subtítulos en bloque, karaoke o palabra a palabra.",
            "Shows captions as a block, karaoke or word by word.",
        ),
    ),
    ToolOption::new(
        "title.captions",
        Level::Basic,
        ClipType::NONE,
        ("Crear subtítulos", "Create captions"),
        (
            "Escribe los subtítulos de lo que se dice.",
            "Writes captions for what is said.",
        ),
    ),
    ToolOption::new(
        "track.add-video",
        Level::Shared,
        ClipType::NONE,
        ("Añadir pista de vídeo", "Add video track"),
        (
            "Crea otra pista de imagen por encima.",
            "Creates another picture track on top.",
        ),
    ),
    ToolOption::new(
        "track.add-audio",
        Level::Shared,
        ClipType::NONE,
        ("Añadir pista de audio", "Add audio track"),
        ("Crea otra pista de sonido.", "Creates another sound track."),
    ),
    ToolOption::new(
        "track.delete",
        Level::Shared,
        ClipType::NONE,
        ("Borrar pista", "Delete track"),
        (
            "Quita una pista con todo lo que tiene.",
            "Removes a track and everything in it.",
        ),
    ),
    ToolOption::new(
        "track.lock",
        Level::Shared,
        ClipType::NONE,
        ("Bloquear pista", "Lock track"),
        (
            "Evita cambios en una pista.",
            "Prevents changes in a track.",
        ),
    ),
    ToolOption::new(
        "track.mute",
        Level::Basic,
        ClipType::NONE,
        ("Silenciar pista", "Mute track"),
        (
            "Quita el sonido de una pista.",
            "Turns off the sound of a track.",
        ),
    ),
    ToolOption::new(
        "track.solo",
        Level::Shared,
        ClipType::NONE,
        ("Oír solo esta pista", "Solo track"),
        (
            "Silencia todas las demás pistas.",
            "Mutes every other track.",
        ),
    ),
    ToolOption::new(
        "track.hide",
        Level::Basic,
        ClipType::NONE,
        ("Ocultar pista", "Hide track"),
        (
            "Deja de enseñar una pista de imagen.",
            "Stops showing a picture track.",
        ),
    ),
    ToolOption::new(
        "timeline.marker",
        Level::Shared,
        ClipType::NONE,
        ("Marcador", "Marker"),
        (
            "Pone o quita una señal en un punto del tiempo.",
            "Adds or removes a mark at a point in time.",
        ),
    ),
    ToolOption::new(
        "timeline.adjustment",
        Level::Cinema,
        ClipType::NONE,
        ("Capa de ajuste", "Adjustment layer"),
        (
            "Aplica color y efectos a todo lo que queda debajo.",
            "Applies color and effects to everything below.",
        ),
    ),
    ToolOption::new(
        "timeline.format",
        Level::Basic,
        ClipType::NONE,
        ("Formato", "Format"),
        (
            "Cambia entre vertical, cuadrado y horizontal.",
            "Changes between vertical, square and horizontal.",
        ),
    ),
];
