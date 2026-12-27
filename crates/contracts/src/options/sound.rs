use super::{ClipType, Level, ToolOption};

const SOUND: &[ClipType] = &[ClipType::Sound];

pub(super) const OPTIONS: &[ToolOption] = &[
    ToolOption::new(
        "sound.equalizer",
        Level::Shared,
        SOUND,
        ("Ecualizador", "Equalizer"),
        (
            "Refuerza o quita graves, medios y agudos, con ajustes como voz clara o teléfono.",
            "Boosts or removes lows, mids and highs, with presets such as clear voice or phone.",
        ),
    ),
    ToolOption::new(
        "sound.compressor",
        Level::Shared,
        SOUND,
        ("Compresor", "Compressor"),
        (
            "Iguala el volumen: baja lo que suena muy fuerte y sube el resto.",
            "Evens the volume: lowers what is too loud and raises the rest.",
        ),
    ),
    ToolOption::new(
        "sound.noise-gate",
        Level::Shared,
        SOUND,
        ("Puerta de ruido", "Noise gate"),
        (
            "Silencia el clip mientras nadie habla.",
            "Silences the clip while nobody speaks.",
        ),
    ),
    ToolOption::new(
        "sound.de-esser",
        Level::Cinema,
        SOUND,
        ("Reducir las eses", "De-esser"),
        (
            "Suaviza las eses que silban en una voz.",
            "Softens the harsh S sounds of a voice.",
        ),
    ),
    ToolOption::new(
        "sound.reverb",
        Level::Shared,
        SOUND,
        ("Reverberación", "Reverb"),
        (
            "Hace que suene como en una sala; el eco sigue un poco después del corte.",
            "Makes it sound like a room; the echo goes on a little after the cut.",
        ),
    ),
    ToolOption::new(
        "sound.pan",
        Level::Cinema,
        SOUND,
        ("Izquierda y derecha", "Pan"),
        (
            "Coloca el sonido hacia un lado.",
            "Places the sound towards one side.",
        ),
    ),
    ToolOption::new(
        "track.sound-effects",
        Level::Cinema,
        SOUND,
        ("Efectos de sonido de la pista", "Track sound effects"),
        (
            "Aplica ecualizador, compresor y los demás efectos a toda una pista.",
            "Applies the equalizer, compressor and other effects to a whole track.",
        ),
    ),
    ToolOption::new(
        "track.meters",
        Level::Shared,
        ClipType::NONE,
        ("Medidores de volumen", "Level meters"),
        (
            "Enseña el volumen de cada pista y el total, y avisa si se satura.",
            "Shows the level of each track and the total, and warns when it overloads.",
        ),
    ),
];
