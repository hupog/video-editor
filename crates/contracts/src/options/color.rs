use super::{ClipType, Level, ToolOption};

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "color.steps",
        Level::Cinema,
        ClipType::GRADED,
        ("Pasos de color", "Color steps"),
        (
            "Encadena varias correcciones, cada una con sus ajustes, su máscara y su fuerza.",
            "Chains several corrections, each with its own settings, mask and strength.",
        ),
    ),
    ToolOption::new(
        "color.curves",
        Level::Cinema,
        ClipType::GRADED,
        ("Curvas por canal", "Channel curves"),
        (
            "Curvas de luz, rojo, verde y azul con los puntos que quieras.",
            "Light, red, green and blue curves with as many points as you want.",
        ),
    ),
    ToolOption::new(
        "color.hue-curves",
        Level::Cinema,
        ClipType::GRADED,
        ("Curvas por tono", "Curves by hue"),
        (
            "Cambia el tono, la saturación o la luz de unos colores y no de otros.",
            "Changes the hue, saturation or light of some colors and not others.",
        ),
    ),
    ToolOption::new(
        "color.tone",
        Level::Cinema,
        ClipType::GRADED,
        ("Corregir un tono", "Correct one tone"),
        (
            "Elige un color, como la piel o el cielo, y cambia solo ese o todo lo demás.",
            "Chooses one color, such as skin or sky, and changes only it or all the rest.",
        ),
    ),
    ToolOption::new(
        "color.balance",
        Level::Shared,
        ClipType::GRADED,
        ("Color automático", "Automatic color"),
        (
            "Equilibra los blancos y la luz como punto de partida que puedes cambiar.",
            "Balances whites and light as a starting point that you can change.",
        ),
    ),
    ToolOption::new(
        "color.match",
        Level::Cinema,
        ClipType::GRADED,
        ("Igualar color", "Match color"),
        (
            "Da a un clip el color de otro clip o de una imagen guardada.",
            "Gives a clip the color of another clip or of a saved still.",
        ),
    ),
    ToolOption::new(
        "color.looks",
        Level::Shared,
        ClipType::GRADED,
        ("Estilos de color", "Color looks"),
        (
            "Pone un estilo preparado o guardado, con la fuerza que elijas, en uno o varios clips.",
            "Puts a ready or saved look on one or more clips, as strong as you choose.",
        ),
    ),
    ToolOption::new(
        "color.compare",
        Level::Cinema,
        ClipType::GRADED,
        ("Comparar color", "Compare color"),
        (
            "Divide el visor entre antes y después, o con una imagen guardada.",
            "Splits the viewer between before and after, or with a saved still.",
        ),
    ),
    ToolOption::new(
        "color.camera",
        Level::Cinema,
        &[ClipType::Video],
        ("Grabación de cámara (log)", "Camera recording (log)"),
        (
            "Interpreta vídeos grabados en S-Log3, C-Log3, V-Log o D-Log.",
            "Reads videos recorded in S-Log3, C-Log3, V-Log or D-Log.",
        ),
    ),
];
