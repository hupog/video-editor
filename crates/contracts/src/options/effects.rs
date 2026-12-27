use super::{ClipType, Level, ToolOption};

const VIDEO: &[ClipType] = &[ClipType::Video];
const PICTURED: &[ClipType] = &[
    ClipType::Video,
    ClipType::Title,
    ClipType::Adjustment,
    ClipType::Shape,
    ClipType::Nested,
];
const MOVED: &[ClipType] = &[
    ClipType::Video,
    ClipType::Title,
    ClipType::Nested,
    ClipType::Shape,
];

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "effect.blend",
        Level::Shared,
        ClipType::PICTURE,
        ("Modo de fusión", "Blend mode"),
        (
            "Elige cómo se mezcla el clip con lo que hay debajo.",
            "Chooses how the clip mixes with what is below.",
        ),
    ),
    ToolOption::new(
        "effect.presets",
        Level::Creator,
        PICTURED,
        ("Efectos guardados", "Saved effects"),
        (
            "Guarda los efectos de un clip con un nombre y los pone en otros.",
            "Keeps the effects of a clip under a name and puts them on others.",
        ),
    ),
    ToolOption::new(
        "effect.curve",
        Level::Cinema,
        PICTURED,
        ("Curva de animación", "Animation curve"),
        (
            "Cambia el ritmo entre dos fotogramas clave.",
            "Changes the pace between two keyframes.",
        ),
    ),
    ToolOption::new(
        "effect.background-fill",
        Level::Creator,
        VIDEO,
        ("Fondo desenfocado", "Blurred background"),
        (
            "Enseña el vídeo entero y rellena los huecos con una copia desenfocada.",
            "Shows the whole video and fills the gaps with a blurred copy.",
        ),
    ),
    ToolOption::new(
        "effect.blur",
        Level::Shared,
        PICTURED,
        ("Desenfoque", "Blur"),
        (
            "Quita nitidez a la imagen por igual.",
            "Softens the whole picture evenly.",
        ),
    ),
    ToolOption::new(
        "effect.directional-blur",
        Level::Cinema,
        PICTURED,
        ("Desenfoque direccional", "Directional blur"),
        (
            "Desenfoca en una dirección, como un movimiento rápido.",
            "Blurs in one direction, like a fast movement.",
        ),
    ),
    ToolOption::new(
        "effect.zoom-blur",
        Level::Creator,
        PICTURED,
        ("Desenfoque de zoom", "Zoom blur"),
        (
            "Desenfoca hacia un punto, como un acercamiento rápido.",
            "Blurs towards a point, like a fast approach.",
        ),
    ),
    ToolOption::new(
        "effect.sharpen",
        Level::Shared,
        PICTURED,
        ("Enfocar", "Sharpen"),
        ("Marca más los detalles.", "Makes the details stand out."),
    ),
    ToolOption::new(
        "effect.glow",
        Level::Shared,
        PICTURED,
        ("Resplandor", "Glow"),
        (
            "Las zonas claras desprenden luz.",
            "The bright areas give off light.",
        ),
    ),
    ToolOption::new(
        "effect.shaped-vignette",
        Level::Cinema,
        PICTURED,
        ("Viñeta ajustable", "Adjustable vignette"),
        (
            "Oscurece los bordes con el tamaño y la suavidad que elijas.",
            "Darkens the edges with the size and softness you choose.",
        ),
    ),
    ToolOption::new(
        "effect.grain",
        Level::Cinema,
        PICTURED,
        ("Grano de película", "Film grain"),
        (
            "Añade el grano de una película de cine.",
            "Adds the grain of a cinema film.",
        ),
    ),
    ToolOption::new(
        "effect.chromatic-aberration",
        Level::Creator,
        PICTURED,
        ("Aberración cromática", "Chromatic aberration"),
        (
            "Separa los colores hacia los bordes.",
            "Splits the colors towards the edges.",
        ),
    ),
    ToolOption::new(
        "effect.glitch",
        Level::Creator,
        PICTURED,
        ("Fallo digital", "Glitch"),
        (
            "Rompe la imagen a saltos, como una señal mala.",
            "Breaks the picture in jumps, like a bad signal.",
        ),
    ),
    ToolOption::new(
        "effect.mirror",
        Level::Creator,
        PICTURED,
        ("Espejo", "Mirror"),
        (
            "Refleja una mitad de la imagen en la otra.",
            "Reflects one half of the picture on the other.",
        ),
    ),
    ToolOption::new(
        "effect.tile",
        Level::Creator,
        PICTURED,
        ("Mosaico", "Tile"),
        (
            "Repite la imagen varias veces.",
            "Repeats the picture several times.",
        ),
    ),
    ToolOption::new(
        "effect.crop",
        Level::Shared,
        PICTURED,
        ("Recortar", "Crop"),
        (
            "Quita una parte de cada lado de la imagen.",
            "Removes a part of each side of the picture.",
        ),
    ),
    ToolOption::new(
        "effect.rounded-corners",
        Level::Creator,
        PICTURED,
        ("Esquinas redondeadas", "Rounded corners"),
        (
            "Redondea las esquinas de la imagen.",
            "Rounds the corners of the picture.",
        ),
    ),
    ToolOption::new(
        "effect.border",
        Level::Shared,
        PICTURED,
        ("Borde", "Border"),
        (
            "Dibuja un marco alrededor de la imagen.",
            "Draws a frame around the picture.",
        ),
    ),
    ToolOption::new(
        "effect.shadow",
        Level::Shared,
        PICTURED,
        ("Sombra", "Shadow"),
        (
            "Pone una sombra detrás de la imagen.",
            "Puts a shadow behind the picture.",
        ),
    ),
    ToolOption::new(
        "effect.shake",
        Level::Creator,
        PICTURED,
        ("Temblor de cámara", "Camera shake"),
        (
            "Mueve la imagen como una cámara en mano.",
            "Moves the picture like a handheld camera.",
        ),
    ),
    ToolOption::new(
        "effect.light-leak",
        Level::Cinema,
        PICTURED,
        ("Fuga de luz", "Light leak"),
        (
            "Pasa manchas de luz de color por la imagen.",
            "Moves patches of colored light over the picture.",
        ),
    ),
    ToolOption::new(
        "effect.flash",
        Level::Creator,
        PICTURED,
        ("Destello", "Flash"),
        (
            "Tiñe la imagen de un color y se apaga.",
            "Fills the picture with a color that fades away.",
        ),
    ),
    ToolOption::new(
        "effect.duotone",
        Level::Creator,
        PICTURED,
        ("Dos tintas", "Duotone"),
        (
            "Pinta las sombras de un color y las luces de otro.",
            "Paints the shadows in one color and the lights in another.",
        ),
    ),
    ToolOption::new(
        "effect.outline",
        Level::Shared,
        PICTURED,
        ("Contorno", "Outline"),
        (
            "Dibuja una línea que sigue la forma de una imagen sin fondo.",
            "Draws a line that follows the shape of a picture without a background.",
        ),
    ),
    ToolOption::new(
        "effect.move-zoom-in",
        Level::Shared,
        MOVED,
        ("Acercamiento lento", "Slow zoom in"),
        (
            "Acerca la imagen poco a poco durante todo el clip.",
            "Gets closer little by little during the whole clip.",
        ),
    ),
    ToolOption::new(
        "effect.move-zoom-out",
        Level::Shared,
        MOVED,
        ("Alejamiento lento", "Slow zoom out"),
        (
            "Aleja la imagen poco a poco durante todo el clip.",
            "Moves away little by little during the whole clip.",
        ),
    ),
    ToolOption::new(
        "effect.move-punch-in",
        Level::Creator,
        MOVED,
        ("Acercamiento de golpe", "Punch-in zoom"),
        (
            "Acerca la imagen de golpe desde el cursor.",
            "Gets closer at once from the playhead.",
        ),
    ),
    ToolOption::new(
        "effect.move-jolt",
        Level::Creator,
        MOVED,
        ("Sacudida", "Jolt"),
        (
            "Sacude la imagen medio segundo desde el cursor.",
            "Shakes the picture for half a second from the playhead.",
        ),
    ),
    ToolOption::new(
        "effect.move-enter-left",
        Level::Creator,
        MOVED,
        ("Entrar desde la izquierda", "Enter from the left"),
        (
            "El clip entra en la pantalla al empezar.",
            "The clip comes into the screen at its start.",
        ),
    ),
    ToolOption::new(
        "effect.move-enter-right",
        Level::Creator,
        MOVED,
        ("Entrar desde la derecha", "Enter from the right"),
        (
            "El clip entra en la pantalla al empezar.",
            "The clip comes into the screen at its start.",
        ),
    ),
    ToolOption::new(
        "effect.move-enter-top",
        Level::Creator,
        MOVED,
        ("Entrar desde arriba", "Enter from the top"),
        (
            "El clip entra en la pantalla al empezar.",
            "The clip comes into the screen at its start.",
        ),
    ),
    ToolOption::new(
        "effect.move-enter-bottom",
        Level::Creator,
        MOVED,
        ("Entrar desde abajo", "Enter from the bottom"),
        (
            "El clip entra en la pantalla al empezar.",
            "The clip comes into the screen at its start.",
        ),
    ),
    ToolOption::new(
        "effect.move-leave-left",
        Level::Creator,
        MOVED,
        ("Salir por la izquierda", "Leave through the left"),
        (
            "El clip sale de la pantalla al terminar.",
            "The clip leaves the screen at its end.",
        ),
    ),
    ToolOption::new(
        "effect.move-leave-right",
        Level::Creator,
        MOVED,
        ("Salir por la derecha", "Leave through the right"),
        (
            "El clip sale de la pantalla al terminar.",
            "The clip leaves the screen at its end.",
        ),
    ),
    ToolOption::new(
        "effect.move-leave-top",
        Level::Creator,
        MOVED,
        ("Salir por arriba", "Leave through the top"),
        (
            "El clip sale de la pantalla al terminar.",
            "The clip leaves the screen at its end.",
        ),
    ),
    ToolOption::new(
        "effect.move-leave-bottom",
        Level::Creator,
        MOVED,
        ("Salir por abajo", "Leave through the bottom"),
        (
            "El clip sale de la pantalla al terminar.",
            "The clip leaves the screen at its end.",
        ),
    ),
    ToolOption::new(
        "transition.dissolve",
        Level::Basic,
        PICTURED,
        ("Disolvencia", "Dissolve"),
        (
            "El clip nuevo aparece poco a poco.",
            "The new clip appears little by little.",
        ),
    ),
    ToolOption::new(
        "transition.through-black",
        Level::Basic,
        PICTURED,
        ("A negro", "Through black"),
        (
            "Un clip se apaga en negro y el otro se enciende.",
            "One clip fades to black and the other one appears.",
        ),
    ),
    ToolOption::new(
        "transition.push-left",
        Level::Creator,
        PICTURED,
        ("Empujar hacia la izquierda", "Push left"),
        (
            "El clip nuevo empuja al anterior fuera de la pantalla.",
            "The new clip pushes the previous one out of the screen.",
        ),
    ),
    ToolOption::new(
        "transition.push-right",
        Level::Creator,
        PICTURED,
        ("Empujar hacia la derecha", "Push right"),
        (
            "El clip nuevo empuja al anterior fuera de la pantalla.",
            "The new clip pushes the previous one out of the screen.",
        ),
    ),
    ToolOption::new(
        "transition.push-up",
        Level::Creator,
        PICTURED,
        ("Empujar hacia arriba", "Push up"),
        (
            "El clip nuevo empuja al anterior fuera de la pantalla.",
            "The new clip pushes the previous one out of the screen.",
        ),
    ),
    ToolOption::new(
        "transition.push-down",
        Level::Creator,
        PICTURED,
        ("Empujar hacia abajo", "Push down"),
        (
            "El clip nuevo empuja al anterior fuera de la pantalla.",
            "The new clip pushes the previous one out of the screen.",
        ),
    ),
    ToolOption::new(
        "transition.slide-left",
        Level::Creator,
        PICTURED,
        ("Deslizar hacia la izquierda", "Slide left"),
        (
            "El clip nuevo entra por encima del anterior.",
            "The new clip comes in over the previous one.",
        ),
    ),
    ToolOption::new(
        "transition.slide-right",
        Level::Creator,
        PICTURED,
        ("Deslizar hacia la derecha", "Slide right"),
        (
            "El clip nuevo entra por encima del anterior.",
            "The new clip comes in over the previous one.",
        ),
    ),
    ToolOption::new(
        "transition.slide-up",
        Level::Creator,
        PICTURED,
        ("Deslizar hacia arriba", "Slide up"),
        (
            "El clip nuevo entra por encima del anterior.",
            "The new clip comes in over the previous one.",
        ),
    ),
    ToolOption::new(
        "transition.slide-down",
        Level::Creator,
        PICTURED,
        ("Deslizar hacia abajo", "Slide down"),
        (
            "El clip nuevo entra por encima del anterior.",
            "The new clip comes in over the previous one.",
        ),
    ),
    ToolOption::new(
        "transition.wipe-left",
        Level::Cinema,
        PICTURED,
        ("Cortinilla hacia la izquierda", "Wipe left"),
        (
            "Una línea recorre la pantalla y descubre el clip nuevo.",
            "A line crosses the screen and uncovers the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.wipe-right",
        Level::Cinema,
        PICTURED,
        ("Cortinilla hacia la derecha", "Wipe right"),
        (
            "Una línea recorre la pantalla y descubre el clip nuevo.",
            "A line crosses the screen and uncovers the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.wipe-up",
        Level::Cinema,
        PICTURED,
        ("Cortinilla hacia arriba", "Wipe up"),
        (
            "Una línea recorre la pantalla y descubre el clip nuevo.",
            "A line crosses the screen and uncovers the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.wipe-down",
        Level::Cinema,
        PICTURED,
        ("Cortinilla hacia abajo", "Wipe down"),
        (
            "Una línea recorre la pantalla y descubre el clip nuevo.",
            "A line crosses the screen and uncovers the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.iris",
        Level::Cinema,
        PICTURED,
        ("Iris", "Iris"),
        (
            "El clip nuevo se abre en un círculo.",
            "The new clip opens in a circle.",
        ),
    ),
    ToolOption::new(
        "transition.zoom",
        Level::Creator,
        PICTURED,
        ("Zoom", "Zoom"),
        (
            "La imagen se acerca y sale en el clip nuevo.",
            "The picture gets closer and comes out in the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.spin",
        Level::Creator,
        PICTURED,
        ("Giro", "Spin"),
        (
            "La imagen gira y para en el clip nuevo.",
            "The picture turns and stops on the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.whip-pan",
        Level::Creator,
        PICTURED,
        ("Barrido rápido", "Whip pan"),
        (
            "La cámara parece girar deprisa de un clip a otro.",
            "The camera seems to turn fast from one clip to the other.",
        ),
    ),
    ToolOption::new(
        "transition.glitch",
        Level::Creator,
        PICTURED,
        ("Fallo digital", "Glitch"),
        (
            "La señal se rompe y vuelve con el clip nuevo.",
            "The signal breaks and comes back with the new clip.",
        ),
    ),
    ToolOption::new(
        "transition.flash",
        Level::Creator,
        PICTURED,
        ("Destello blanco", "White flash"),
        (
            "Un golpe de luz blanca tapa el cambio.",
            "A burst of white light hides the change.",
        ),
    ),
    ToolOption::new(
        "transition.blur",
        Level::Cinema,
        PICTURED,
        ("Disolvencia desenfocada", "Blurred dissolve"),
        (
            "Los dos clips se desenfocan mientras se mezclan.",
            "Both clips lose focus while they mix.",
        ),
    ),
    ToolOption::new(
        "transition.light-dissolve",
        Level::Cinema,
        PICTURED,
        ("Disolvencia de luz", "Light dissolve"),
        (
            "Las zonas claras del clip nuevo aparecen primero.",
            "The bright areas of the new clip appear first.",
        ),
    ),
];
