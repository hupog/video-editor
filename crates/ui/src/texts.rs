use contracts::{JobKind, LanguageDto, ServiceError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    Spanish,
    English,
}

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
        }
    }

    pub(crate) fn error(self, error: &ServiceError) -> String {
        match error {
            ServiceError::NotFound { .. } => self
                .pick("Ese elemento ya no existe.", "That item no longer exists.")
                .into(),
            ServiceError::Invalid { reason } => {
                format!(
                    "{}: {reason}",
                    self.pick("No se puede hacer", "Not possible")
                )
            }
            ServiceError::Conflict { .. } => self
                .pick(
                    "El proyecto ha cambiado. Inténtalo otra vez.",
                    "The project changed. Try again.",
                )
                .into(),
            ServiceError::Cancelled => self.pick("Cancelado.", "Cancelled.").into(),
            ServiceError::Unavailable { service, .. } if service == "speech" => self
                .pick(
                    "Falta el modelo de voz para analizar el vídeo. Elígelo en Ajustes, en la pantalla inicial.",
                    "Analyzing the video needs a speech model. Choose it in Settings, on the start screen.",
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
                .pick("Ha tardado demasiado.", "It took too long.")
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
                    "La IA no ha logrado un montaje válido. Prueba con otra petición.",
                    "The assistant could not make a valid edit. Try another request.",
                )
                .into(),
            ServiceError::Internal { diagnostic_id } => format!(
                "{} {diagnostic_id}",
                self.pick("Error interno. Código:", "Internal error. Code:")
            ),
        }
    }
}
