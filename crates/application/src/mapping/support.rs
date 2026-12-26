use contracts::{AiCallDto, AiOutcomeDto, AiPurposeDto, GraphicsDto, WebFileDto};
use domain::{AiCall, AiOutcome, AiPurpose, Graphics, StoredFile};

const fn purpose(purpose: AiPurpose) -> AiPurposeDto {
    match purpose {
        AiPurpose::Draft => AiPurposeDto::Draft,
        AiPurpose::Change => AiPurposeDto::Change,
        AiPurpose::Script => AiPurposeDto::Script,
        AiPurpose::Post => AiPurposeDto::Post,
        AiPurpose::Test => AiPurposeDto::Test,
    }
}

const fn outcome(outcome: AiOutcome) -> AiOutcomeDto {
    match outcome {
        AiOutcome::Answered => AiOutcomeDto::Answered,
        AiOutcome::Interrupted => AiOutcomeDto::Interrupted,
        AiOutcome::Unauthorized => AiOutcomeDto::Unauthorized,
        AiOutcome::UnknownModel => AiOutcomeDto::UnknownModel,
        AiOutcome::Unavailable => AiOutcomeDto::Unavailable,
        AiOutcome::Timeout => AiOutcomeDto::Timeout,
        AiOutcome::Refused => AiOutcomeDto::Refused,
        AiOutcome::Unreadable => AiOutcomeDto::Unreadable,
    }
}

pub(crate) fn call(call: AiCall) -> AiCallDto {
    AiCallDto {
        at_ms: call.at_ms,
        purpose: purpose(call.purpose),
        connection: super::connection_to(call.connection),
        model: call.model,
        input_tokens: call.input_tokens,
        output_tokens: call.output_tokens,
        duration_ms: call.duration_ms,
        outcome: outcome(call.outcome),
    }
}

pub(crate) fn web_file(file: StoredFile) -> WebFileDto {
    let name = file.name.rsplit('/').next().unwrap_or_default().to_owned();
    WebFileDto {
        id: file.name,
        name,
        bytes: file.bytes,
    }
}

pub(crate) fn graphics(found: Graphics) -> GraphicsDto {
    GraphicsDto {
        name: found.name,
        is_software: found.is_software,
    }
}
