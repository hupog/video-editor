use contracts::{JobKind, LanguageDto, ServiceError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Spanish,
    English,
}

const NO_SHARED_SOUND: &str = "no shared sound: ";

const REASONS: [(&str, &str, &str); 45] = [
    (
        "example must be a video",
        "El ejemplo tiene que ser un vídeo.",
        "The example must be a video.",
    ),
    (
        "valid .cube",
        "Ese archivo no es una LUT 3D .cube válida.",
        "That file is not a valid 3D .cube LUT.",
    ),
    (
        "no face was found",
        "No he encontrado ninguna cara en este clip.",
        "No face was found in this clip.",
    ),
    (
        "can follow a face",
        "Solo los clips de vídeo pueden seguir una cara.",
        "Only video clips can follow a face.",
    ),
    (
        "keyframe is outside",
        "Lleva el cursor dentro del clip para animarlo.",
        "Move the playhead inside the clip to animate it.",
    ),
    (
        "is locked",
        "La pista está bloqueada. Desbloquéala con la L de su cabecera.",
        "The track is locked. Unlock it with the L in its header.",
    ),
    (
        "cut must be inside",
        "Coloca el corte dentro del clip.",
        "Place the cut inside the clip.",
    ),
    (
        "needs an adjacent clip",
        "Hace falta otro clip pegado a este.",
        "Another clip next to this one is needed.",
    ),
    (
        "no gap",
        "Aquí no hay ningún hueco que cerrar.",
        "There is no gap to close here.",
    ),
    (
        "does not apply to this kind",
        "Ese cambio no sirve para este tipo de clip.",
        "That change does not work on this kind of clip.",
    ),
    (
        "contains itself or is more than",
        "Un clip anidado no puede contenerse a sí mismo ni tener más de cuatro niveles.",
        "A nested clip cannot contain itself or have more than four levels.",
    ),
    (
        "nested sequences have too many clips",
        "Hay demasiados clips anidados unos dentro de otros.",
        "There are too many clips nested inside others.",
    ),
    (
        "nested sequence",
        "Ese clip anidado ya no existe en este proyecto.",
        "That nested clip no longer exists in this project.",
    ),
    (
        "overlapping clips",
        "No cabe: chocaría con otro clip de la pista.",
        "It does not fit: it would overlap another clip in the track.",
    ),
    (
        "starts before zero",
        "No se puede poner antes del principio.",
        "It cannot go before the beginning.",
    ),
    (
        "has no duration",
        "El clip se quedaría sin duración.",
        "The clip would have no duration.",
    ),
    (
        "does not belong in this kind",
        "Ese clip no puede ir en esa pista.",
        "That clip cannot go in that track.",
    ),
    (
        "outside its source",
        "No queda más material en el vídeo original.",
        "There is no more material in the original file.",
    ),
    (
        "has an invalid value",
        "Ese valor no es válido.",
        "That value is not valid.",
    ),
    (
        "does not exist",
        "Ese elemento ya no existe.",
        "That item no longer exists.",
    ),
    (
        "the brief is empty",
        "Escribe qué vídeo quieres.",
        "Write what video you want.",
    ),
    (
        "minimum duration",
        "La duración mínima tiene que ser menor que la máxima.",
        "The minimum duration must be below the maximum.",
    ),
    (
        "model name",
        "El nombre del modelo no es válido.",
        "The model name is not valid.",
    ),
    (
        "analyze at least one",
        "Espera a que se analice al menos un vídeo.",
        "Wait until at least one video is analyzed.",
    ),
    (
        "replace a source file",
        "Elige otro nombre: ese archivo es uno de tus vídeos originales.",
        "Choose another name: that file is one of your original videos.",
    ),
    (
        "no speech was found",
        "No hay voz analizada en la pista principal ni en la voz en off.",
        "There is no analyzed speech in the main track or in the voice-over.",
    ),
    (
        "nothing is said in the file",
        "No se ha reconocido voz en el archivo.",
        "No speech was recognized in the file.",
    ),
    (
        "file has no sound",
        "Ese archivo no tiene sonido.",
        "That file has no sound.",
    ),
    (
        "timeline is empty",
        "La línea de tiempo está vacía.",
        "The timeline is empty.",
    ),
    (
        "needs a name",
        "Ponle un nombre al vídeo.",
        "Give the video a name.",
    ),
    (
        "at least one file",
        "Elige al menos un archivo.",
        "Choose at least one file.",
    ),
    (
        "request is empty",
        "Escribe qué quieres cambiar.",
        "Write what you want to change.",
    ),
    (
        "nothing to paste",
        "No hay nada que pegar.",
        "There is nothing to paste.",
    ),
    (
        "clipboard is not valid",
        "Lo copiado ya no sirve. Vuelve a copiarlo.",
        "The copied content is no longer valid. Copy it again.",
    ),
    (
        "speed must be",
        "La velocidad debe estar entre 10 % y 1000 %.",
        "The speed must be between 10 % and 1000 %.",
    ),
    (
        "analyze this video first",
        "Este vídeo aún no está analizado.",
        "This video is not analyzed yet.",
    ),
    (
        "no change of shot",
        "En este clip no hay cambios de plano.",
        "This clip has no change of shot.",
    ),
    (
        "version needs a name",
        "Escribe un nombre de hasta 80 letras.",
        "Write a name of up to 80 letters.",
    ),
    (
        "cannot receive those settings",
        "Esos ajustes no sirven para los clips elegidos.",
        "Those settings do not apply to the chosen clips.",
    ),
    (
        "media does not fit in the track",
        "Ese medio no sirve para esta pista.",
        "That media does not suit this track.",
    ),
    (
        "clip has no source media",
        "Este clip no viene de un archivo.",
        "This clip does not come from a file.",
    ),
    (
        "choose at least one clip",
        "Elige al menos un clip.",
        "Choose at least one clip.",
    ),
    (
        "only the chosen part can change",
        "Ese cambio tocaría algo fuera de lo elegido. No se ha cambiado nada.",
        "That change would touch something outside the chosen part. Nothing changed.",
    ),
    (
        "do not share their edges",
        "El vídeo y su audio no empiezan y acaban a la vez. Sepáralos primero.",
        "The picture and its sound do not start and end together. Unlink them first.",
    ),
    (
        "there is no gap",
        "No hay huecos que cerrar.",
        "There are no gaps to close.",
    ),
    (
        "text is empty",
        "El texto está vacío.",
        "The text is empty.",
    ),
    (
        "file is not supported",
        "Este tipo de archivo no se puede usar.",
        "This kind of file cannot be used.",
    ),
    (
        "search is empty",
        "Escribe qué quieres buscar.",
        "Write what you want to search for.",
    ),
    (
        "web file is too large",
        "Ese archivo es demasiado grande. Elige otro.",
        "That file is too large. Choose another one.",
    ),
    (
        "needs two recordings",
        "Elige al menos dos grabaciones de la misma escena, y que una sea un vídeo.",
        "Choose at least two recordings of the same scene, one of them a video.",
    ),
    (
        "nine cameras at most",
        "Una multicámara admite nueve cámaras como mucho.",
        "A multicam takes nine cameras at most.",
    ),
    (
        "recording of a multicam needs sound",
        "Todas las grabaciones necesitan sonido, porque se sincronizan por él.",
        "Every recording needs sound, because sound is what aligns them.",
    ),
    (
        "camera was not recording",
        "Esa cámara no estaba grabando en este momento.",
        "That camera was not recording at this moment.",
    ),
    (
        "the length of",
        "No se sabe cuánto dura una de las grabaciones.",
        "The length of one of the recordings is unknown.",
    ),
    (
        NO_SHARED_SOUND,
        "No encuentro un sonido común a todas. Esta no coincide con las demás",
        "No sound is shared by all of them. This one does not match the others",
    ),
];

impl From<LanguageDto> for Language {
    fn from(language: LanguageDto) -> Self {
        match language {
            LanguageDto::Spanish => Self::Spanish,
            LanguageDto::English => Self::English,
        }
    }
}

impl From<Language> for LanguageDto {
    fn from(language: Language) -> Self {
        match language {
            Language::Spanish => Self::Spanish,
            Language::English => Self::English,
        }
    }
}

impl Language {
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Spanish => Self::English,
            Self::English => Self::Spanish,
        }
    }

    pub(crate) const fn pick(self, spanish: &'static str, english: &'static str) -> &'static str {
        match self {
            Self::Spanish => spanish,
            Self::English => english,
        }
    }

    pub(crate) const fn job(self, kind: JobKind) -> &'static str {
        match kind {
            JobKind::Import => self.pick("Importando", "Importing"),
            JobKind::Analysis => self.pick("Analizando", "Analyzing"),
            JobKind::Draft => self.pick("Generando borrador", "Generating draft"),
            JobKind::Refinement => self.pick("Aplicando cambios", "Applying changes"),
            JobKind::Export => self.pick("Exportando", "Exporting"),
            JobKind::Download => self.pick("Descargando", "Downloading"),
            JobKind::Multicam => self.pick("Sincronizando cámaras", "Aligning cameras"),
            JobKind::Preview => {
                self.pick("Preparando vista previa ligera", "Preparing light preview")
            }
            JobKind::Script => self.pick("Escribiendo el guion", "Writing the script"),
            JobKind::Example => self.pick("Midiendo el ejemplo", "Measuring the example"),
            JobKind::Voice => self.pick("Añadiendo la voz", "Adding the voice"),
        }
    }

    fn reason(self, reason: &str) -> String {
        let known = REASONS.iter().find(|(part, ..)| reason.contains(part));
        known.map_or_else(
            || {
                format!(
                    "{}: {reason}",
                    self.pick("No se puede hacer", "Not possible")
                )
            },
            |(_, spanish, english)| {
                let text = self.pick(spanish, english);
                match reason.split_once(NO_SHARED_SOUND) {
                    Some((_, file)) => format!("{text}: {file}"),
                    None => text.into(),
                }
            },
        )
    }

    pub(crate) fn error(self, error: &ServiceError) -> String {
        match error {
            ServiceError::NotFound { .. } => self
                .pick("Ese elemento ya no existe.", "That item no longer exists.")
                .into(),
            ServiceError::Invalid { reason } => self.reason(reason),
            ServiceError::Conflict { .. } => self
                .pick(
                    "El proyecto ha cambiado. Inténtalo otra vez.",
                    "The project changed. Try again.",
                )
                .into(),
            ServiceError::Cancelled => self.pick("Cancelado.", "Cancelled.").into(),
            ServiceError::Unavailable { service, .. } if service == "speech" => self
                .pick(
                    "Falta el modelo de voz. Elígelo en Ajustes, en la pantalla inicial.",
                    "The speech model is missing. Choose it in Settings, on the start screen.",
                )
                .into(),
            ServiceError::Unavailable { service, .. } if service == "microphone" => self
                .pick(
                    "No encuentro ningún micrófono. Conéctalo o revisa los permisos de Windows.",
                    "No microphone was found. Connect one or check the Windows permissions.",
                )
                .into(),
            ServiceError::Unavailable { service, .. } if service == "web" => self
                .pick(
                    "No hay conexión a internet. Compruébala y busca otra vez; el resto del editor funciona.",
                    "There is no internet connection. Check it and search again; the rest of the editor works.",
                )
                .into(),
            ServiceError::Unavailable { service, .. } if service == "web-busy" => self
                .pick(
                    "Esa web no admite más peticiones por ahora. Espera un rato o prueba con la otra.",
                    "That site accepts no more requests for now. Wait a while or try the other one.",
                )
                .into(),
            ServiceError::Unavailable { service, .. } if service == "web-source" => self
                .pick(
                    "Esa web no ha contestado bien. Prueba con otro resultado o con la otra web.",
                    "That site did not answer properly. Try another result or the other site.",
                )
                .into(),
            ServiceError::Unavailable { .. } => self
                .pick(
                    "La IA no está disponible. Pruébala en Ajustes de IA; el resto del editor funciona.",
                    "The assistant is unavailable. Test it in AI settings; the rest of the editor works.",
                )
                .into(),
            ServiceError::AssistantOff => self
                .pick(
                    "No has elegido una IA para esto. Elígela en Ajustes de IA.",
                    "No AI is chosen for this. Choose one in AI settings.",
                )
                .into(),
            ServiceError::Timeout => self
                .pick(
                    "La IA no ha contestado a tiempo. Comprueba tu conexión a internet; el resto del editor funciona.",
                    "The assistant did not answer in time. Check your internet connection; the rest of the editor works.",
                )
                .into(),
            ServiceError::VersionMismatch { .. } => self
                .pick("Versión no compatible.", "Incompatible version.")
                .into(),
            ServiceError::ConsentRequired => self
                .pick(
                    "Hace falta tu permiso para enviar datos a la nube.",
                    "Your permission is needed to send data to the cloud.",
                )
                .into(),
            ServiceError::Unauthorized => self
                .pick(
                    "La IA no ha aceptado tu sesión o tu clave. Revísala en Ajustes de IA.",
                    "The assistant rejected your sign-in or key. Check AI settings.",
                )
                .into(),
            ServiceError::AssistantFailed { .. } => self
                .pick(
                    "La IA no ha logrado un resultado válido. Prueba con otra petición.",
                    "The assistant could not make a valid result. Try another request.",
                )
                .into(),
            ServiceError::Internal { diagnostic_id } => format!(
                "{} {diagnostic_id}",
                self.pick("Error interno. Código:", "Internal error. Code:")
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rejected_edit_is_explained_without_identifiers() {
        let error = ServiceError::Invalid {
            reason: "track 01a2a9e8-04a9-7499-b12a-105ef788b166 is locked".into(),
        };
        let spanish = Language::Spanish.error(&error);
        assert!(spanish.starts_with("La pista está bloqueada"));
        assert!(!spanish.contains("01a2a9e8"));
        assert!(
            Language::English
                .error(&error)
                .starts_with("The track is locked")
        );
    }

    #[test]
    fn a_recording_that_does_not_match_is_named() {
        let error = ServiceError::Invalid {
            reason: "no shared sound: fiesta.mp4".into(),
        };
        let shown = Language::Spanish.error(&error);
        assert!(shown.ends_with("no coincide con las demás: fiesta.mp4"));
    }
}
