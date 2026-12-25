use anthropic::error::RequestError;
use anthropic::types::beta::messages::{
    BetaCacheControl, BetaContentBlock, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam,
    BetaMessage, BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaTool, BetaToolInputSchema,
    BetaToolResultBlockParam, MessageCreateParams,
};
use anthropic::types::models::ModelListParams;
use anthropic::{ApiErrorKind, CallError, Client};
use async_trait::async_trait;
use domain::{AiError, AiProvider, AssistantTurn, ChatMessage, ChatRequest, ToolCall, Usage};

const MAX_TOKENS: i64 = 16_000;
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

pub struct Claude {
    client: Client,
    model: String,
}

impl Claude {
    pub const fn new(client: Client, model: String) -> Self {
        Self { client, model }
    }

    pub fn from_env(model: String) -> Result<Self, AiError> {
        let client = Client::from_env().map_err(|_| AiError::Unauthorized)?;
        Ok(Self::new(client, model))
    }

    pub async fn available() -> Result<Vec<String>, AiError> {
        let client = Client::from_env().map_err(|_| AiError::Unauthorized)?;
        let page = client
            .models()
            .list(ModelListParams::new())
            .await
            .map_err(|error| failure(&error))?;
        Ok(page.data.into_iter().map(|model| model.id).collect())
    }

    fn params(&self, request: &ChatRequest) -> Result<MessageCreateParams, AiError> {
        let messages: Vec<_> = request.messages.iter().map(message).collect();
        let mut params = MessageCreateParams::new(self.model.as_str(), messages, MAX_TOKENS)
            .system(request.system.as_str())
            .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium))
            .cache_control(BetaCacheControl::ephemeral())
            .add_beta(FALLBACK_BETA)
            .fallbacks(BetaFallbacksParam::Default);
        for tool in &request.tools {
            let schema = BetaToolInputSchema::try_from(tool.input_schema.clone())
                .map_err(|error| AiError::Protocol(error.to_string()))?;
            params = params.add_tool(
                BetaTool::new(tool.name.as_str(), schema)
                    .description(tool.description.clone())
                    .strict(true),
            );
        }
        Ok(params)
    }
}

fn message(message: &ChatMessage) -> BetaMessageParam {
    match message {
        ChatMessage::User(text) => BetaMessageParam::user(text.as_str()),
        ChatMessage::Assistant(turn) => BetaMessageParam::from_raw(turn.native.clone()),
        ChatMessage::ToolResults(results) => {
            let blocks: Vec<BetaContentBlockParam> = results
                .iter()
                .map(|result| {
                    BetaToolResultBlockParam::new(result.call_id.as_str())
                        .content(result.content.as_str())
                        .is_error(result.is_error)
                        .into()
                })
                .collect();
            BetaMessageParam::user(blocks)
        }
    }
}

fn keep_replayable(reply: &mut BetaMessage) {
    let fallback = reply
        .content
        .iter()
        .rposition(|block| block.kind() == "fallback")
        .unwrap_or(0);
    let mut index = 0;
    reply.content.retain(|block| {
        let refused = index < fallback;
        index += 1;
        match block {
            BetaContentBlock::Text(text) => !text.text.is_empty(),
            BetaContentBlock::Thinking(_)
            | BetaContentBlock::RedactedThinking(_)
            | BetaContentBlock::ToolUse(_) => !refused,
            _ => true,
        }
    });
}

fn failure(error: &CallError) -> AiError {
    match error {
        CallError::Api(error) => match error.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => AiError::Unauthorized,
            ApiErrorKind::NotFound => AiError::UnknownModel,
            ApiErrorKind::RateLimit | ApiErrorKind::Overloaded => AiError::RateLimited {
                retry_after_ms: error
                    .retry_after()
                    .and_then(|wait| u64::try_from(wait.as_millis()).ok()),
            },
            _ => AiError::Protocol(error.to_string()),
        },
        CallError::Request(
            RequestError::MissingCredentials { .. } | RequestError::Credentials(_),
        ) => AiError::Unauthorized,
        CallError::Timeout(_) => AiError::Timeout,
        CallError::Connection(_) => AiError::Unavailable,
        other => AiError::Protocol(other.to_string()),
    }
}

fn tokens(count: i64) -> u64 {
    u64::try_from(count).unwrap_or(0)
}

#[async_trait]
impl AiProvider for Claude {
    fn model(&self) -> &str {
        &self.model
    }

    fn is_remote(&self) -> bool {
        true
    }

    async fn converse(&self, request: &ChatRequest) -> Result<AssistantTurn, AiError> {
        let params = self.params(request)?;
        let mut reply = self
            .client
            .beta()
            .messages()
            .create(params)
            .await
            .map_err(|error| failure(&error))?;
        let calls_are_complete = match &reply.stop_reason {
            Some(BetaStopReason::ToolUse) => true,
            Some(BetaStopReason::EndTurn | BetaStopReason::PauseTurn) => false,
            Some(BetaStopReason::Refusal) => return Err(AiError::Refused),
            other => {
                let reason = other.as_ref().map_or("no reason", |reason| reason.as_str());
                return Err(AiError::Incomplete(reason.to_owned()));
            }
        };
        keep_replayable(&mut reply);
        let usage = Usage {
            input_tokens: tokens(reply.usage.input_tokens)
                + tokens(reply.usage.cache_read_input_tokens.unwrap_or(0))
                + tokens(reply.usage.cache_creation_input_tokens.unwrap_or(0)),
            output_tokens: tokens(reply.usage.output_tokens),
        };
        let calls = if calls_are_complete {
            reply
                .tool_uses()
                .map(|call| ToolCall {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    input: call.input.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let native = serde_json::to_value(BetaMessageParam::from(reply))
            .map_err(|error| AiError::Protocol(error.to_string()))?;
        Ok(AssistantTurn {
            calls,
            native,
            usage,
        })
    }
}
