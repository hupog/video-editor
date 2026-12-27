use async_trait::async_trait;
use domain::{AiError, AiProvider, AssistantTurn, ChatMessage, ChatRequest, ToolCall, Usage};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

const CONTEXT_TOKENS: u32 = 32_768;
const TIMEOUT: Duration = Duration::from_secs(120);
const LIST_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Ollama {
    client: Client,
    endpoint: Url,
    model: String,
}

#[derive(Deserialize)]
struct Reply {
    message: Value,
    done_reason: Option<String>,
    #[serde(default)]
    prompt_eval_count: u64,
    #[serde(default)]
    eval_count: u64,
}

#[derive(Default, Deserialize)]
struct Calls {
    #[serde(default)]
    tool_calls: Vec<Call>,
}

#[derive(Deserialize)]
struct Installed {
    models: Vec<InstalledModel>,
}

#[derive(Deserialize)]
struct InstalledModel {
    name: String,
    #[serde(default)]
    capabilities: Option<Vec<String>>,
}

impl InstalledModel {
    fn can_edit(&self) -> bool {
        self.capabilities.as_ref().is_none_or(|capabilities| {
            ["completion", "tools"]
                .iter()
                .all(|needed| capabilities.iter().any(|found| found == needed))
        })
    }
}

#[derive(Deserialize)]
struct Call {
    function: Function,
}

#[derive(Deserialize)]
struct Function {
    name: String,
    #[serde(default)]
    arguments: Value,
}

fn is_local(address: &Url) -> bool {
    matches!(
        address.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    )
}

fn runs_in_the_cloud(model: &str) -> bool {
    let name = model.trim().to_lowercase();
    name.rsplit_once(':')
        .is_some_and(|(_, tag)| tag == "cloud" || tag.ends_with("-cloud"))
}

impl Ollama {
    pub fn new(base: &str, model: String) -> Result<Self, AiError> {
        let endpoint = Url::parse(base)
            .and_then(|base| base.join("/api/chat"))
            .map_err(|error| AiError::Protocol(error.to_string()))?;
        let mut client = Client::builder().timeout(TIMEOUT).redirect(Policy::none());
        if is_local(&endpoint) {
            client = client.no_proxy();
        }
        let client = client.build().map_err(|error| failure(&error))?;
        Ok(Self {
            client,
            endpoint,
            model,
        })
    }

    pub async fn installed(&self) -> Result<Vec<String>, AiError> {
        let mut address = self.endpoint.clone();
        address.set_path("/api/tags");
        let installed: Installed = self
            .client
            .get(address)
            .timeout(LIST_TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| failure(&error))?
            .json()
            .await
            .map_err(|error| failure(&error))?;
        Ok(installed
            .models
            .into_iter()
            .filter(InstalledModel::can_edit)
            .map(|model| model.name)
            .collect())
    }

    fn body(&self, request: &ChatRequest) -> Value {
        let mut messages = vec![json!({"role": "system", "content": request.system})];
        for message in &request.messages {
            match message {
                ChatMessage::User(text) => messages.push(json!({"role": "user", "content": text})),
                ChatMessage::Assistant(turn) => messages.push(turn.native.clone()),
                ChatMessage::ToolResults(results) => {
                    messages.extend(results.iter().map(|result| {
                        let prefix = if result.is_error { "error: " } else { "" };
                        json!({
                            "role": "tool",
                            "tool_name": result.name,
                            "content": format!("{prefix}{}", result.content),
                        })
                    }));
                }
            }
        }
        let tools: Vec<_> = request
            .tools
            .iter()
            .map(|tool| {
                json!({"type": "function", "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                }})
            })
            .collect();
        json!({
            "model": self.model,
            "messages": messages,
            "tools": tools,
            "stream": false,
            "think": false,
            "keep_alive": "5m",
            "options": {"num_ctx": CONTEXT_TOKENS, "temperature": 0.3},
        })
    }
}

fn failure(error: &reqwest::Error) -> AiError {
    if error.is_timeout() {
        AiError::Timeout
    } else if error.is_connect() || error.is_request() {
        AiError::Unavailable
    } else {
        AiError::Protocol(error.to_string())
    }
}

#[async_trait]
impl AiProvider for Ollama {
    fn model(&self) -> &str {
        &self.model
    }

    fn is_remote(&self) -> bool {
        !is_local(&self.endpoint) || runs_in_the_cloud(&self.model)
    }

    async fn converse(&self, request: &ChatRequest) -> Result<AssistantTurn, AiError> {
        let response = self
            .client
            .post(self.endpoint.clone())
            .json(&self.body(request))
            .send()
            .await
            .map_err(|error| failure(&error))?;
        match response.status() {
            StatusCode::NOT_FOUND => {
                return Err(AiError::UnknownModel);
            }
            StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
                return Err(AiError::RateLimited {
                    retry_after_ms: None,
                });
            }
            _ => {}
        }
        let reply: Reply = response
            .error_for_status()
            .map_err(|error| failure(&error))?
            .json()
            .await
            .map_err(|error| failure(&error))?;
        if reply.done_reason.as_deref() == Some("length") {
            return Err(AiError::Incomplete("length".into()));
        }
        let calls: Calls = serde_json::from_value(reply.message.clone())
            .map_err(|error| AiError::Protocol(error.to_string()))?;
        Ok(AssistantTurn {
            calls: calls
                .tool_calls
                .into_iter()
                .enumerate()
                .map(|(index, call)| ToolCall {
                    id: index.to_string(),
                    name: call.function.name,
                    input: call.function.arguments,
                })
                .collect(),
            native: reply.message,
            usage: Usage {
                input_tokens: reply.prompt_eval_count,
                output_tokens: reply.eval_count,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    fn answer(head: String, body: &'static str) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]).unwrap();
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 {head}\r\nconnection: close\r\ncontent-length: {length}\r\n\r\n{body}"
            )
            .unwrap();
        });
        (address, served)
    }

    #[test]
    fn a_model_that_runs_in_the_cloud_or_another_computer_is_remote() {
        let is_remote = |base: &str, model: &str| {
            let provider = Ollama::new(base, model.into()).unwrap();
            provider.is_remote()
        };
        let own = "http://localhost:11434";
        for model in ["gpt-oss:120b-cloud", "glm-4.6:cloud", "Kimi-K2:1T-Cloud"] {
            assert!(is_remote(own, model), "{model}");
        }
        for model in ["gpt-oss:20b", "qwen3", "cloud-poet:7b"] {
            assert!(!is_remote(own, model), "{model}");
        }
        assert!(is_remote("http://192.168.1.20:11434", "qwen3"));
    }

    #[tokio::test]
    async fn the_material_is_never_forwarded_to_another_address() {
        let (elsewhere, reached) = answer("200 OK".into(), r#"{"message":{"content":""}}"#);
        let (local, _) = answer(
            format!("307 Temporary Redirect\r\nlocation: {elsewhere}/api/chat"),
            "",
        );
        let provider = Ollama::new(&local, "model".into()).unwrap();
        assert!(!provider.is_remote());
        let request = ChatRequest {
            system: String::new(),
            tools: Vec::new(),
            messages: vec![ChatMessage::User("private transcript".into())],
        };
        assert!(provider.converse(&request).await.is_err());
        assert!(!reached.is_finished());
    }
}
