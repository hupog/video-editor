use crate::assistant::limited;
use crate::mapping;
use contracts::ServiceError;
use domain::{AiProvider, CancelFlag, ChatMessage, ChatRequest, ToolResult, ToolSpec};
use serde_json::Value;

const MAX_CORRECTIONS: usize = 2;

pub(crate) struct Order {
    pub(crate) system: &'static str,
    pub(crate) tool: ToolSpec,
    pub(crate) message: String,
}

pub(crate) async fn deliver<T: Send>(
    provider: &dyn AiProvider,
    order: Order,
    cancel: &CancelFlag,
    progress: impl Fn(f32) + Send,
    accept: impl Fn(Value) -> Result<T, String> + Send,
) -> Result<T, ServiceError> {
    limited(cancel, converse(provider, order, progress, accept)).await
}

async fn converse<T: Send>(
    provider: &dyn AiProvider,
    order: Order,
    progress: impl Fn(f32) + Send,
    accept: impl Fn(Value) -> Result<T, String> + Send,
) -> Result<T, ServiceError> {
    let tool = order.tool.name.clone();
    let mut request = ChatRequest {
        system: order.system.into(),
        tools: vec![order.tool],
        messages: vec![ChatMessage::User(order.message)],
    };
    let mut last_error = format!("{tool} was not called");
    for round in 0..=MAX_CORRECTIONS {
        progress(f32::from(u8::try_from(round).unwrap_or(u8::MAX)) / 4.0);
        let turn = provider
            .converse(&request)
            .await
            .map_err(|error| mapping::provider(&error))?;
        let calls = turn.calls.clone();
        request.messages.push(ChatMessage::Assistant(turn));
        let mut results = Vec::with_capacity(calls.len());
        for call in calls {
            let outcome = if call.name == tool {
                accept(call.input)
            } else {
                Err(format!("unknown tool; call {tool}"))
            };
            match outcome {
                Ok(delivered) => return Ok(delivered),
                Err(error) => {
                    tracing::debug!(tool = call.name, error, "delivery rejected");
                    last_error.clone_from(&error);
                    results.push(ToolResult {
                        call_id: call.id,
                        name: call.name,
                        content: error,
                        is_error: true,
                    });
                }
            }
        }
        request.messages.push(if results.is_empty() {
            ChatMessage::User(format!("Deliver the result by calling {tool}."))
        } else {
            ChatMessage::ToolResults(results)
        });
    }
    Err(ServiceError::AssistantFailed { reason: last_error })
}
