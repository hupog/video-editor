use contracts::{JobKind, ServiceError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Language {
    #[default]
    Spanish,
    English,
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
            ServiceError::Unavailable { .. } => self
                .pick(
                    "La IA no está disponible. El resto del editor funciona.",
                    "The assistant is unavailable. The rest of the editor works.",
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
                    "La clave de la IA no es válida.",
                    "The assistant key is not valid.",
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
