use super::{ClipType, Level, ToolOption};

const TEXT: &[ClipType] = &[ClipType::Title, ClipType::Caption];
const TITLE: &[ClipType] = &[ClipType::Title];
const CAPTION: &[ClipType] = &[ClipType::Caption];
const SHAPE: &[ClipType] = &[ClipType::Shape];
const DRAWN: &[ClipType] = &[ClipType::Title, ClipType::Caption, ClipType::Shape];

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "title.own-design",
        Level::Creator,
        TEXT,
        ("Diseño propio", "Own design"),
        (
            "Da a un texto su propio aspecto, distinto del resto.",
            "Gives one text its own look, apart from the rest.",
        ),
    ),
    ToolOption::new(
        "title.outline",
        Level::Creator,
        TEXT,
        ("Contorno del texto", "Text outline"),
        (
            "Cambia el color y el grosor del borde de las letras.",
            "Changes the color and width of the edge of the letters.",
        ),
    ),
    ToolOption::new(
        "title.shadow",
        Level::Creator,
        TEXT,
        ("Sombra del texto", "Text shadow"),
        (
            "Pone una sombra detrás de las letras.",
            "Puts a shadow behind the letters.",
        ),
    ),
    ToolOption::new(
        "title.background",
        Level::Creator,
        TEXT,
        ("Fondo del texto", "Text background"),
        (
            "Pone un recuadro de color detrás del texto.",
            "Puts a colored box behind the text.",
        ),
    ),
    ToolOption::new(
        "title.layout",
        Level::Creator,
        TEXT,
        ("Alineación y espacios", "Alignment and spacing"),
        (
            "Alinea el texto y separa sus letras y líneas.",
            "Aligns the text and spaces its letters and lines.",
        ),
    ),
    ToolOption::new(
        "title.motion",
        Level::Creator,
        DRAWN,
        ("Entrada y salida animadas", "Animated entrance and exit"),
        (
            "Hace que un texto o una forma aparezca y se vaya con movimiento.",
            "Makes a text or a shape appear and leave with movement.",
        ),
    ),
    ToolOption::new(
        "title.shape",
        Level::Creator,
        SHAPE,
        ("Formas", "Shapes"),
        (
            "Dibuja rectángulos, elipses, líneas y flechas.",
            "Draws rectangles, ellipses, lines and arrows.",
        ),
    ),
    ToolOption::new(
        "title.lower-third",
        Level::Creator,
        ClipType::NONE,
        ("Rótulo con nombre y cargo", "Lower third"),
        (
            "Presenta a una persona con su nombre y su cargo.",
            "Introduces a person with their name and role.",
        ),
    ),
    ToolOption::new(
        "title.credits",
        Level::Cinema,
        TITLE,
        ("Créditos finales", "End credits"),
        (
            "Hace subir un texto largo por la pantalla.",
            "Rolls a long text up the screen.",
        ),
    ),
    ToolOption::new(
        "title.counter",
        Level::Creator,
        TITLE,
        ("Contador y cuenta atrás", "Counter and countdown"),
        (
            "Enseña un número que sube o baja solo.",
            "Shows a number that goes up or down by itself.",
        ),
    ),
    ToolOption::new(
        "title.progress-bar",
        Level::Creator,
        ClipType::NONE,
        ("Barra de progreso", "Progress bar"),
        (
            "Pone abajo una barra que se llena a lo largo del vídeo.",
            "Puts a bar at the bottom that fills up along the video.",
        ),
    ),
    ToolOption::new(
        "title.caption-limits",
        Level::Shared,
        CAPTION,
        (
            "Letras y líneas por subtítulo",
            "Letters and lines per caption",
        ),
        (
            "Limita el ancho y las líneas y reparte los subtítulos largos.",
            "Limits the width and the lines and divides long captions.",
        ),
    ),
    ToolOption::new(
        "title.caption-list",
        Level::Shared,
        CAPTION,
        ("Lista de subtítulos", "Caption list"),
        (
            "Corrige textos y tiempos en una lista, y divide o une subtítulos.",
            "Corrects texts and times in a list, and splits or joins captions.",
        ),
    ),
    ToolOption::new(
        "title.import-subtitles",
        Level::Shared,
        ClipType::NONE,
        ("Importar subtítulos", "Import subtitles"),
        (
            "Trae los subtítulos de un archivo SRT o VTT.",
            "Brings the captions of an SRT or VTT file.",
        ),
    ),
    ToolOption::new(
        "export.subtitles",
        Level::Shared,
        ClipType::NONE,
        (
            "Subtítulos en archivo aparte",
            "Subtitles in their own file",
        ),
        (
            "Guarda los subtítulos en un archivo SRT o VTT.",
            "Saves the captions in an SRT or VTT file.",
        ),
    ),
    ToolOption::new(
        "title.sticker",
        Level::Creator,
        ClipType::NONE,
        ("Pegatina", "Sticker"),
        (
            "Pone una imagen sin fondo encima del vídeo.",
            "Puts a picture without a background over the video.",
        ),
    ),
];
