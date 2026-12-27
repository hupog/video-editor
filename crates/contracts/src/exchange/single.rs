use super::LossKindDto;

impl LossKindDto {
    pub(super) const fn single(self) -> (&'static str, &'static str) {
        match self {
            Self::Reversed
            | Self::SpeedChanges
            | Self::Looks
            | Self::SoundLevels
            | Self::Disabled
            | Self::Overlaps
            | Self::Nested
            | Self::PacedNested
            | Self::KeptPitch
            | Self::NoPicture
            | Self::NoSound
            | Self::OutsideMedia => self.single_clip(),
            Self::MissingMedia => (
                "1 archivo que no se ha encontrado: sus clips se ven como «No se encuentra el archivo» hasta que importes un archivo con el mismo nombre",
                "1 file that was not found: its clips are shown as missing until you import a file with the same name",
            ),
            Self::MovedByTimecode => (
                "1 archivo leído desde su principio, porque su código de tiempo no empieza en cero",
                "1 file read from its start, because its timecode does not start at zero",
            ),
            Self::Transitions => (
                "1 transición, que queda como corte",
                "1 transition, kept as a cut",
            ),
            Self::Titles => (
                "1 título, que no se lleva",
                "1 title, which is not carried over",
            ),
            Self::Captions => (
                "1 subtítulo, que no se lleva",
                "1 caption, which is not carried over",
            ),
            Self::Adjustments => (
                "1 capa de ajuste, que no se lleva",
                "1 adjustment layer, which is not carried over",
            ),
            Self::Tracks => (
                "1 corte o pista que no cabe",
                "1 cut or track that does not fit",
            ),
            Self::Shapes => (
                "1 forma, que no se lleva",
                "1 shape, which is not carried over",
            ),
            Self::SoundEffects => (
                "1 clip o pista con efectos de sonido, que no se llevan",
                "1 clip or track with sound effects, which are not carried over",
            ),
            Self::Unsupported => (
                "1 elemento que este editor no conoce",
                "1 item this editor does not know",
            ),
            Self::OtherVersions => (
                "1 montaje más en el archivo: solo se ha leído el primero",
                "1 more edit in the file: only the first one was read",
            ),
            Self::FrameRate => (
                "Los fotogramas por segundo son distintos de los del proyecto: los clips siguen en su segundo exacto",
                "The frame rate is different from the project: clips stay at their exact second",
            ),
        }
    }

    const fn single_clip(self) -> (&'static str, &'static str) {
        match self {
            Self::NoPicture => (
                "1 clip sin imagen, porque su archivo no la tiene",
                "1 clip without a picture, because its file has none",
            ),
            Self::NoSound => (
                "1 clip sin sonido, porque su archivo no lo tiene",
                "1 clip without sound, because its file has none",
            ),
            Self::OutsideMedia => (
                "1 clip recortado o quitado, porque pide una parte que su archivo no tiene",
                "1 clip shortened or removed, because it asks for a part its file does not have",
            ),
            Self::SpeedChanges => (
                "1 clip de velocidad variable, que queda con su velocidad media",
                "1 clip with variable speed, kept at its average speed",
            ),
            Self::Reversed => (
                "1 clip al revés o parado, que queda hacia delante a velocidad normal",
                "1 reversed or frozen clip, kept forward at normal speed",
            ),
            Self::Looks => (
                "1 clip con color, efectos, diseño, máscara, posición o animación, que no se llevan",
                "1 clip with color, effects, design, mask, position or animation, which are not carried over",
            ),
            Self::SoundLevels => (
                "1 clip con volumen, fundidos o limpieza de voz, que no se llevan",
                "1 clip with volume, fades or voice cleaning, which are not carried over",
            ),
            Self::Disabled => (
                "1 clip desactivado, que no se lleva",
                "1 disabled clip, which is not carried over",
            ),
            Self::Overlaps => (
                "1 clip cambiado de pista, porque coincidía con otro",
                "1 clip moved to another track, because it was on top of another one",
            ),
            Self::KeptPitch => (
                "1 clip que conserva el tono de la voz, que hay que volver a activar en el otro programa",
                "1 clip that keeps the pitch of the voice, which must be turned on again in the other program",
            ),
            Self::PacedNested => (
                "1 clip anidado al revés, congelado o de velocidad variable, que no se lleva",
                "1 nested clip that is reversed, frozen or of variable speed, which is not carried over",
            ),
            _ => (
                "1 clip anidado, que va desplegado",
                "1 nested clip, which is unfolded",
            ),
        }
    }
}
