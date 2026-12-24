use ai_providers::Claude;
use anthropic::transport::mock::MockHttpClient;
use domain::{AiError, AiProvider, ChatMessage, ChatRequest, ToolResult, ToolSpec};
use serde_json::{Value, json};

fn reply(stop_reason: &str, content: &Value) -> String {
    json!({
        "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
        "content": content, "stop_reason": stop_reason, "stop_sequence": null,
        "usage": {"input_tokens": 10, "cache_read_input_tokens": 90, "output_tokens": 7},
    })
    .to_string()
}

fn request() -> ChatRequest {
    ChatRequest {
        system: "Edit videos.".into(),
        tools: vec![ToolSpec {
            name: "finish_draft".into(),
            description: "Closes the edit.".into(),
            input_schema: json!({
                "type": "object", "additionalProperties": false,
                "properties": {"summary": {"type": "string"}}, "required": ["summary"],
            }),
        }],
        messages: vec![ChatMessage::User("Hola".into())],
    }
}

fn provider(api: &MockHttpClient) -> Claude {
    Claude::new(api.client(), "claude-opus-5-6".into())
}

#[tokio::test]
async fn tool_calls_and_signed_thinking_are_sent_back_unchanged() {
    let api = MockHttpClient::new();
    let content = json!([
        {"type": "thinking", "thinking": "", "signature": "signed"},
        {"type": "tool_use", "id": "t1", "name": "finish_draft", "input": {"summary": "Listo"}},
    ]);
    api.push_json(200, reply("tool_use", &content));
    api.push_json(
        200,
        reply("end_turn", &json!([{"type": "text", "text": "Hecho"}])),
    );
    let provider = provider(&api);
    let mut request = request();
    let turn = provider.converse(&request).await.unwrap();
    assert_eq!(turn.calls[0].input, json!({"summary": "Listo"}));
    assert_eq!(
        (turn.usage.input_tokens, turn.usage.output_tokens),
        (100, 7)
    );

    let first = api.last_request().json();
    assert_eq!(first["tools"][0]["strict"], json!(true));
    assert_eq!(first["fallbacks"], json!("default"));
    assert_eq!(first["output_config"]["effort"], json!("medium"));

    request.messages.push(ChatMessage::Assistant(turn));
    request
        .messages
        .push(ChatMessage::ToolResults(vec![ToolResult {
            call_id: "t1".into(),
            name: "finish_draft".into(),
            content: "too short".into(),
            is_error: true,
        }]));
    let turn = provider.converse(&request).await.unwrap();
    assert_eq!(turn.calls, []);
    let second = api.last_request().json();
    assert_eq!(
        second["messages"][1]["content"][0]["signature"],
        json!("signed")
    );
    assert_eq!(second["messages"][1]["content"][1]["id"], json!("t1"));
    assert_eq!(second["messages"][2]["content"][0]["is_error"], json!(true));
}

#[tokio::test]
async fn calls_of_a_model_that_refused_are_dropped_before_the_fallback() {
    let api = MockHttpClient::new();
    let content = json!([
        {"type": "tool_use", "id": "old", "name": "finish_draft", "input": {"summary": "a"}},
        {"type": "fallback", "from": {"model": "claude-opus-5-6"}, "to": {"model": "claude-opus-4-8"},
         "trigger": {"type": "refusal"}},
        {"type": "tool_use", "id": "new", "name": "finish_draft", "input": {"summary": "b"}},
    ]);
    api.push_json(200, reply("tool_use", &content));
    let turn = provider(&api).converse(&request()).await.unwrap();
    let ids: Vec<_> = turn.calls.iter().map(|call| call.id.as_str()).collect();
    assert_eq!(ids, ["new"]);
    assert_eq!(turn.native["content"][0]["type"], json!("fallback"));
}

#[tokio::test]
async fn incomplete_and_refused_replies_run_no_tools() {
    let api = MockHttpClient::new();
    let content = json!([{"type": "tool_use", "id": "t1", "name": "finish_draft", "input": {}}]);
    for reason in ["max_tokens", "schema_enforcement_failed", "refusal"] {
        api.push_json(200, reply(reason, &content));
        let error = provider(&api).converse(&request()).await.unwrap_err();
        match reason {
            "refusal" => assert!(matches!(error, AiError::Refused)),
            _ => assert!(matches!(error, AiError::Incomplete(found) if found == reason)),
        }
    }
}
