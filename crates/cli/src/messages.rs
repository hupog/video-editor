use contracts::ServiceError;

pub(crate) fn explain(error: &ServiceError) -> String {
    match error {
        ServiceError::NotFound { entity } => format!("no existe: {entity}"),
        ServiceError::Invalid { reason } => format!("petición no válida: {reason}"),
        ServiceError::Conflict { current_revision } => {
            format!("el proyecto ha cambiado; va por la revisión {current_revision}")
        }
        ServiceError::Cancelled => "cancelado".into(),
        ServiceError::Unavailable { service, .. } if service == "web" => {
            "no hay conexión a internet".into()
        }
        ServiceError::Unavailable { service, .. } if service == "web-busy" => {
            "esa web no admite más peticiones por ahora; espera o prueba con la otra".into()
        }
        ServiceError::Unavailable { service, .. } if service == "speech" => {
            "falta el modelo de voz: elígelo en los Ajustes de la aplicación o con VIDEO_EDITOR_SPEECH_MODEL"
                .into()
        }
        ServiceError::Unavailable { service, .. } if service == "assistant" => {
            "la IA no está disponible; si está en la nube, comprueba tu conexión a internet, o pruébala con «ai test»"
                .into()
        }
        ServiceError::Unavailable { service, .. } => format!("no disponible: {service}"),
        ServiceError::AssistantOff => {
            "no hay ninguna IA elegida para esta tarea: usa «ai set»".into()
        }
        ServiceError::Timeout => "la operación ha tardado demasiado".into(),
        ServiceError::VersionMismatch { expected, found } => {
            format!("versión {found} no compatible, se esperaba {expected}")
        }
        ServiceError::ConsentRequired => {
            "hace falta tu permiso para enviar textos y números a la nube; con «preview» ves cuáles. Para darlo, ejecuta «consent true»"
                .into()
        }
        ServiceError::Unauthorized => "el proveedor de IA ha rechazado las credenciales".into(),
        ServiceError::AssistantFailed { reason } => {
            format!("la IA no ha logrado un resultado válido: {reason}")
        }
        ServiceError::Internal { diagnostic_id } => {
            format!("error interno; búscalo en el registro con {diagnostic_id}")
        }
    }
}
