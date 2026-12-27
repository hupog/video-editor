use contracts::{JobKind, LanguageDto, ServiceError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Spanish,
    English,
}

const NO_SHARED_SOUND: &str = "no shared sound: ";
const MISSING_FILE: &str = "a media file is missing: ";

const REASONS: [(&str, &str, &str); 124] = [
    (
        MISSING_FILE,
        "Un vídeo o sonido ya no está donde estaba. Devuélvelo a su carpeta o impórtalo desde la nueva; tu montaje no cambia. Falta",
        "A video or sound is no longer where it was. Put it back or import it from its new folder; your edit does not change. Missing",
    ),
    (
        "the disk is full",
        "No queda espacio en el disco. Libera espacio e inténtalo otra vez; lo que ya estaba guardado no se pierde.",
        "The disk is full. Free some space and try again; what was already saved is not lost.",
    ),
    (
        "up to 8 color steps",
        "Un clip admite hasta 8 pasos de color. Quita alguno antes.",
        "A clip takes up to 8 color steps. Remove one first.",
    ),
    (
        "clip has no color changes",
        "Este clip no tiene cambios de color que guardar.",
        "This clip has no color changes to save.",
    ),
    (
        "ready look already has",
        "Ese nombre es de un estilo preparado. Elige otro.",
        "That is the name of a ready look. Choose another.",
    ),
    (
        "matched to itself",
        "Un clip no se puede igualar consigo mismo.",
        "A clip cannot be matched to itself.",
    ),
    (
        "no picture at that time",
        "Lleva el cursor a una imagen del vídeo para guardarla.",
        "Move the playhead over a picture of the video to save it.",
    ),
    (
        "up to 30 stills",
        "Un proyecto guarda hasta 30 imágenes. Borra alguna antes.",
        "A project keeps up to 30 stills. Delete one first.",
    ),
    (
        "name is empty or too long",
        "Escribe un nombre de hasta 60 letras.",
        "Write a name of up to 60 letters.",
    ),
    (
        "does not have this color step",
        "Ese paso de color ya no está en el clip.",
        "That color step is no longer on the clip.",
    ),
    (
        "the subtitle file cannot be read",
        "No se puede leer ese archivo de subtítulos.",
        "That subtitle file cannot be read.",
    ),
    (
        "is larger than 5 MB",
        "Ese archivo pesa más de 5 MB; no parece un archivo de subtítulos.",
        "That file is larger than 5 MB; it does not look like a subtitle file.",
    ),
    (
        "no subtitles that can be read",
        "En ese archivo no hay subtítulos que se puedan leer. Usa un archivo SRT o VTT.",
        "That file has no subtitles that can be read. Use an SRT or VTT file.",
    ),
    (
        "more than 5000 subtitles",
        "Ese archivo tiene más de 5000 subtítulos. Divídelo en varios.",
        "That file has more than 5000 subtitles. Divide it into several.",
    ),
    (
        "every subtitle starts after",
        "Todos los subtítulos de ese archivo empiezan después del final del vídeo.",
        "Every subtitle of that file starts after the end of the video.",
    ),
    (
        "caption has only one word",
        "Ese subtítulo tiene una sola palabra y no se puede dividir.",
        "That caption has only one word and cannot be split.",
    ),
    (
        "no caption after this one",
        "No hay ningún subtítulo después de este.",
        "There is no caption after this one.",
    ),
    (
        "caption must end after it starts",
        "El subtítulo tiene que acabar después de empezar.",
        "The caption must end after it starts.",
    ),
    (
        "must end in .srt or .vtt",
        "El nombre del archivo tiene que acabar en .srt o .vtt.",
        "The file name must end in .srt or .vtt.",
    ),
    (
        "the video has no captions",
        "Este vídeo no tiene subtítulos.",
        "This video has no captions.",
    ),
    (
        "subtitle file cannot be written",
        "No se puede guardar el archivo de subtítulos en esa carpeta.",
        "The subtitle file cannot be saved in that folder.",
    ),
    (
        "nothing to write about",
        "Todavía no hay nada que contar: añade al montaje un vídeo analizado o un título.",
        "There is nothing to tell yet: add an analyzed video or a title to the timeline.",
    ),
    (
        "text to publish is too long",
        "El texto para publicar es demasiado largo y no se ha guardado.",
        "The text to publish is too long and was not saved.",
    ),
    (
        "example as disliked",
        "Marcaste ese vídeo con «No me gusta», así que no se usa como ejemplo.",
        "You marked that video as disliked, so it is not used as an example.",
    ),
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
        "can be stabilised",
        "Solo se estabilizan los clips de vídeo.",
        "Only video clips can be stabilised.",
    ),
    (
        "too long to be stabilised",
        "El clip es demasiado largo para estabilizarlo entero. Córtalo y estabiliza las partes movidas.",
        "The clip is too long to be stabilised whole. Cut it and stabilise the shaky parts.",
    ),
    (
        "too much measured camera",
        "El proyecto ya tiene demasiado vídeo estabilizado. Quita la estabilización de algún clip.",
        "The project already has too much stabilised video. Turn it off on some clip.",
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
        "no music with a clear beat",
        "No se oye música con un ritmo claro. Pon una canción en una pista de audio.",
        "No music with a clear beat is heard. Place a song on an audio track.",
    ),
    (
        "already on the beat",
        "Los cortes ya coinciden con el ritmo.",
        "The cuts are already on the beat.",
    ),
    (
        "no cut can move to a beat",
        "Ningún corte se puede mover: están lejos de un golpe, no queda material o se cortaría una palabra.",
        "No cut can move: they are far from a beat, there is no material left or a word would be cut.",
    ),
    (
        "no filler words or long silences",
        "No he encontrado muletillas ni silencios largos.",
        "No filler words or long silences were found.",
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
        "this is not a brand package",
        "Ese archivo no es un kit de marca del editor.",
        "That file is not a brand kit of the editor.",
    ),
    (
        "brand package is damaged",
        "El archivo del kit está dañado. Pide que te lo envíen otra vez.",
        "The kit file is damaged. Ask for it again.",
    ),
    (
        "brand file is too large",
        "Ese archivo es demasiado grande: 20 MB para letras y logos, 500 MB para vídeos.",
        "That file is too large: 20 MB for fonts and logos, 500 MB for videos.",
    ),
    (
        "brand file is missing",
        "Falta un archivo del kit de marca. Añádelo otra vez en la pestaña Marca.",
        "A file of the brand kit is missing. Add it again in the Brand tab.",
    ),
    (
        "brand kit is empty",
        "Tu kit de marca está vacío. Créalo en la pantalla inicial, pestaña Marca.",
        "Your brand kit is empty. Create it on the start screen, Brand tab.",
    ),
    (
        "font must be a valid",
        "La letra tiene que ser un archivo .ttf u .otf correcto.",
        "The font must be a valid .ttf or .otf file.",
    ),
    (
        "logo must be a PNG",
        "El logo tiene que ser una imagen PNG, JPG o WebP de menos de 8192 píxeles de lado.",
        "The logo must be a PNG, JPG or WebP picture under 8192 pixels per side.",
    ),
    (
        "intro and outro must be",
        "La entrada y el cierre tienen que ser vídeos de dos minutos como mucho.",
        "The intro and outro must be videos of up to two minutes.",
    ),
    (
        "a name in the brand kit",
        "Hay un nombre vacío, repetido o de más de 60 letras en el kit.",
        "A name in the kit is empty, repeated or longer than 60 letters.",
    ),
    (
        "brand kit has too many",
        "El kit admite 24 colores, letras, logos o plantillas como mucho.",
        "The kit takes at most 24 colors, fonts, logos or templates.",
    ),
    (
        "in the brand kit is not valid",
        "Hay un dato del kit de marca que no es válido.",
        "Something in the brand kit is not valid.",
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
    (
        "nothing between the two marks",
        "No hay nada entre esos dos puntos.",
        "There is nothing between those two points.",
    ),
    (
        "the bit rate must be",
        "La calidad tiene que estar entre 500 y 200000 kb/s.",
        "The quality must be between 500 and 200000 kb/s.",
    ),
    (
        "the canvas must have",
        "El lienzo tiene que medir números pares y como mucho 8192 píxeles de lado.",
        "The canvas must have even sides of at most 8192 pixels.",
    ),
    (
        "only .fcpxml and .edl",
        "Solo se pueden traer archivos .fcpxml y .edl.",
        "Only .fcpxml and .edl files can be brought.",
    ),
    (
        "an EDL has at most",
        "Un EDL admite 999 cortes como mucho y este montaje tiene más. Usa FCPXML.",
        "An EDL allows at most 999 cuts and this edit has more. Use FCPXML.",
    ),
    (
        "nothing that can be placed",
        "Ese montaje no tiene nada que se pueda traer.",
        "That edit has nothing that can be brought.",
    ),
    (
        "the file cannot be written",
        "No se ha podido guardar el archivo. Comprueba la carpeta.",
        "The file could not be saved. Check the folder.",
    ),
    (
        "the file defines entities",
        "Ese archivo no es de fiar y no se ha abierto.",
        "That file is not safe and was not opened.",
    ),
    (
        "not valid XML",
        "Ese archivo está dañado o no es un montaje.",
        "That file is damaged or is not an edit.",
    ),
    (
        "not an FCPXML",
        "Ese archivo no es un FCPXML.",
        "That file is not an FCPXML.",
    ),
    (
        "has no edit inside",
        "Ese archivo no contiene ningún montaje.",
        "That file contains no edit.",
    ),
    (
        "the file has no cuts",
        "Ese EDL no contiene ningún corte.",
        "That EDL contains no cuts.",
    ),
    (
        "is not a valid time",
        "Ese montaje tiene un tiempo imposible y no se ha abierto.",
        "That edit has an impossible time and was not opened.",
    ),
    (
        "too many clips",
        "Ese montaje tiene demasiados clips.",
        "That edit has too many clips.",
    ),
    (
        "a title can have at most",
        "Un título admite hasta 8.000 letras. Repártelo en varios.",
        "A title takes up to 8,000 characters. Split it into several.",
    ),
    (
        "ends after 24 hours",
        "Un montaje dura como mucho 24 horas.",
        "An edit lasts at most 24 hours.",
    ),
    ("the name is empty", "Escribe un nombre.", "Write a name."),
    (
        "the clip has no effects",
        "Este clip no tiene efectos que guardar.",
        "This clip has no effects to save.",
    ),
    (
        "no clips were chosen",
        "Elige antes uno o varios clips.",
        "Choose one or more clips first.",
    ),
    (
        "the file cannot be read",
        "No se puede leer ese archivo. Comprueba que existe y que no está abierto en otro programa.",
        "That file cannot be read. Check that it exists and that no other program has it open.",
    ),
    (
        "the file is too large",
        "Ese archivo es demasiado grande para ser un montaje.",
        "That file is too large to be an edit.",
    ),
    (
        "a caption can have at most",
        "Un subtítulo admite hasta 8.000 letras. Repártelo en varios.",
        "A caption takes up to 8,000 characters. Split it into several.",
    ),
    (
        "a name can have at most",
        "Un nombre admite hasta 200 letras.",
        "A name takes up to 200 characters.",
    ),
    (
        "a note can have at most",
        "La nota de un marcador admite hasta 2.000 letras.",
        "The note of a marker takes up to 2,000 characters.",
    ),
    (
        "a variable speed can have at most",
        "Una velocidad variable admite hasta 200 puntos.",
        "A variable speed takes up to 200 points.",
    ),
    (
        "picture has too many pixels",
        "Esa imagen es demasiado grande: hasta 200 megapíxeles.",
        "That picture is too large: up to 200 megapixels.",
    ),
    (
        "a sticker must be a picture",
        "Una pegatina tiene que ser una imagen, mejor PNG o WebP sin fondo.",
        "A sticker must be a picture, best a PNG or WebP without a background.",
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
            JobKind::Post => self.pick("Escribiendo el texto", "Writing the text"),
            JobKind::Voice => self.pick("Añadiendo la voz", "Adding the voice"),
            JobKind::Stabilisation => self.pick("Midiendo el temblor", "Measuring the shake"),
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
                let named = [NO_SHARED_SOUND, MISSING_FILE];
                let file = named.iter().find_map(|part| reason.split_once(part));
                file.map_or_else(|| text.into(), |(_, file)| format!("{text}: {file}"))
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
                    "La IA no está disponible. Si está en la nube, comprueba tu conexión a internet; puedes probarla en Ajustes de IA. El resto del editor funciona.",
                    "The assistant is unavailable. If it is in the cloud, check your internet connection; you can test it in AI settings. The rest of the editor works.",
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

    #[test]
    fn a_moved_file_and_a_full_disk_are_explained() {
        let shown = |reason: &str| {
            let reason = reason.into();
            Language::Spanish.error(&ServiceError::Invalid { reason })
        };
        let moved = shown("a media file is missing: playa.mp4");
        assert!(moved.ends_with("Falta: playa.mp4"), "{moved}");
        assert!(shown("the disk is full").starts_with("No queda espacio"));
    }
}
