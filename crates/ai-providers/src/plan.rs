use async_trait::async_trait;
use domain::{
    AiError, AiProvider, AssistantTurn, ChatMessage, ChatRequest, ToolCall, ToolSpec, Usage,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(120);
const ROLE: &str = "You act only by requesting the calls described in the message. Reply only with the JSON asked for.";
const REPLY_RULES: &str = "\
Reply with a JSON object with `message` (a short note) and `calls`, the list of tool calls you request, in order. \
Each call has `name` and `arguments`, a JSON object encoded as a string that follows the tool's schema. \
You will receive the result of every call in the next message.";
const PAID_KEYS: [&str; 2] = ["ANTHROPIC_API_KEY", "CODEX_API_KEY"];
const OFFLINE: [&str; 9] = [
    "connection error",
    "unable to connect",
    "connection refused",
    "econnrefused",
    "enotfound",
    "eai_again",
    "fetch failed",
    "error sending request",
    "dns error",
];
const CLAUDE_ALIASES: [&str; 3] = ["sonnet", "opus", "haiku"];
const CODEX_OFF: [&str; 10] = [
    "shell_tool",
    "unified_exec",
    "apps",
    "plugins",
    "multi_agent",
    "browser_use",
    "computer_use",
    "image_generation",
    "view_image",
    "hooks",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanProgram {
    Claude,
    Codex,
}

pub struct Plan {
    program: PlanProgram,
    model: String,
}

#[derive(Deserialize)]
struct Reply {
    calls: Vec<RequestedCall>,
}

#[derive(Deserialize)]
struct RequestedCall {
    name: String,
    arguments: String,
}

#[derive(Deserialize)]
struct Catalog {
    models: Vec<CatalogModel>,
}

#[derive(Deserialize)]
struct CatalogModel {
    slug: String,
    #[serde(default)]
    visibility: String,
}

#[derive(Debug)]
struct Answer {
    session: String,
    reply: Value,
    usage: Usage,
}

fn reply_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "message": {"type": "string"},
            "calls": {"type": "array", "items": {
                "type": "object",
                "properties": {"name": {"type": "string"}, "arguments": {"type": "string"}},
                "required": ["name", "arguments"],
                "additionalProperties": false,
            }},
        },
        "required": ["message", "calls"],
        "additionalProperties": false,
    })
}

fn describe(tool: &ToolSpec) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "arguments": tool.input_schema,
    })
}

fn message(message: &ChatMessage) -> String {
    match message {
        ChatMessage::User(text) => text.clone(),
        ChatMessage::Assistant(_) => String::new(),
        ChatMessage::ToolResults(results) => results
            .iter()
            .map(|result| {
                json!({
                    "call": result.name,
                    "failed": result.is_error,
                    "result": result.content,
                })
                .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn prompt(request: &ChatRequest) -> (Option<String>, String) {
    let last = request.messages.iter().rposition(|message| {
        matches!(message, ChatMessage::Assistant(turn) if turn.native["session"].is_string())
    });
    let new = &request.messages[last.map_or(0, |index| index + 1)..];
    let text = new.iter().map(message).collect::<Vec<_>>().join("\n");
    let session = last.and_then(|index| match &request.messages[index] {
        ChatMessage::Assistant(turn) => turn.native["session"].as_str().map(str::to_owned),
        _ => None,
    });
    if session.is_some() {
        return (session, text);
    }
    let tools: Vec<_> = request.tools.iter().map(describe).collect();
    let tools = Value::Array(tools);
    let first = format!(
        "{}\n\n{REPLY_RULES}\n\n<tools>\n{tools}\n</tools>\n\n{text}",
        request.system
    );
    (None, first)
}

fn failure(text: &str) -> AiError {
    let lower = text.to_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if lower.contains("model") && mentions(&["not exist", "not supported", "not found"]) {
        AiError::UnknownModel
    } else if mentions(&["log in", "login", "logged", "sign in", "authenticat", "401"]) {
        AiError::Unauthorized
    } else if mentions(&OFFLINE) {
        AiError::Unavailable
    } else if mentions(&["limit", "overloaded", "429", "529"]) {
        AiError::RateLimited {
            retry_after_ms: None,
        }
    } else {
        AiError::Protocol(text.chars().take(300).collect())
    }
}

fn unreadable(error: &serde_json::Error) -> AiError {
    AiError::Protocol(error.to_string())
}

fn claude_answer(output: &str) -> Result<Answer, AiError> {
    let reply: Value = serde_json::from_str(output).map_err(|_| failure(output))?;
    let text = reply["result"].as_str().unwrap_or_default();
    if reply["is_error"] == true {
        return Err(failure(text));
    }
    let count = |name: &str| reply["usage"][name].as_u64().unwrap_or(0);
    let structured = match &reply["structured_output"] {
        Value::Null => return Err(AiError::Incomplete("no structured reply".into())),
        found => found.clone(),
    };
    Ok(Answer {
        session: reply["session_id"].as_str().unwrap_or_default().into(),
        reply: structured,
        usage: Usage {
            input_tokens: count("input_tokens")
                + count("cache_read_input_tokens")
                + count("cache_creation_input_tokens"),
            output_tokens: count("output_tokens"),
        },
    })
}

fn codex_answer(output: &str) -> Result<Answer, AiError> {
    let mut session = String::new();
    let mut last = None;
    let mut usage = Usage::default();
    for event in output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    {
        match event["type"].as_str() {
            Some("thread.started") => {
                session = event["thread_id"].as_str().unwrap_or_default().into();
            }
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                last = event["item"]["text"].as_str().map(str::to_owned);
            }
            Some("turn.completed") => {
                usage.input_tokens = event["usage"]["input_tokens"].as_u64().unwrap_or(0);
                usage.output_tokens = event["usage"]["output_tokens"].as_u64().unwrap_or(0);
            }
            Some("turn.failed") => {
                return Err(failure(
                    event["error"]["message"].as_str().unwrap_or_default(),
                ));
            }
            _ => {}
        }
    }
    let last = last.ok_or_else(|| failure(output))?;
    Ok(Answer {
        session,
        reply: serde_json::from_str(&last).map_err(|error| unreadable(&error))?,
        usage,
    })
}

fn turn(answer: Answer) -> Result<AssistantTurn, AiError> {
    let reply: Reply = serde_json::from_value(answer.reply).map_err(|error| unreadable(&error))?;
    let calls = reply
        .calls
        .into_iter()
        .enumerate()
        .map(|(index, call)| ToolCall {
            id: index.to_string(),
            name: call.name,
            input: serde_json::from_str(&call.arguments).unwrap_or(Value::Null),
        })
        .collect();
    Ok(AssistantTurn {
        calls,
        native: json!({"session": answer.session}),
        usage: answer.usage,
    })
}

fn without_paid_keys(program: &str) -> Command {
    let mut command = Command::new(program);
    for name in PAID_KEYS {
        command.env_remove(name);
    }
    command
}

impl Plan {
    pub const fn new(program: PlanProgram, model: String) -> Self {
        Self { program, model }
    }

    fn arguments(&self, session: Option<&str>) -> Vec<String> {
        let mut arguments: Vec<String> = Vec::new();
        let mut add = |values: &[&str]| arguments.extend(values.iter().map(ToString::to_string));
        match self.program {
            PlanProgram::Claude => {
                add(&["-p", "--output-format", "json", "--effort", "medium"]);
                add(&[
                    "--tools",
                    "",
                    "--strict-mcp-config",
                    "--setting-sources",
                    "",
                ]);
                add(&["--disable-slash-commands", "--system-prompt", ROLE]);
                add(&["--json-schema", &reply_schema().to_string()]);
                if !self.model.is_empty() {
                    add(&["--model", &self.model]);
                }
                if let Some(session) = session {
                    add(&["--resume", session]);
                }
            }
            PlanProgram::Codex => {
                add(&["exec"]);
                if session.is_some() {
                    add(&["resume"]);
                }
                add(&["--json", "--skip-git-repo-check"]);
                add(&["--ignore-user-config", "--ignore-rules"]);
                add(&["-c", "sandbox_mode=read-only", "-c", "web_search=disabled"]);
                add(&["-c", "model_reasoning_effort=medium"]);
                for feature in CODEX_OFF {
                    add(&["--disable", feature]);
                }
                if !self.model.is_empty() {
                    add(&["--model", &self.model]);
                }
                if let Some(session) = session {
                    add(&[session]);
                }
                add(&["-"]);
            }
        }
        arguments
    }

    const fn name(&self) -> &'static str {
        match self.program {
            PlanProgram::Claude => "claude",
            PlanProgram::Codex => "codex",
        }
    }

    fn native(&self, arguments: &[String], schema: Option<&Path>) -> Command {
        let mut command = without_paid_keys(self.name());
        command.args(arguments).current_dir(std::env::temp_dir());
        if let Some(schema) = schema {
            command.arg("--output-schema").arg(schema);
        }
        command
    }

    fn inside_login_shell(&self, arguments: &[String], schema: Option<&Path>) -> Command {
        let mut command = without_paid_keys("/bin/zsh");
        command
            .args([
                "-ilc",
                "unset ANTHROPIC_API_KEY CODEX_API_KEY; exec \"$@\"",
                "zsh",
                self.name(),
            ])
            .args(arguments)
            .current_dir(std::env::temp_dir());
        if let Some(schema) = schema {
            command.arg("--output-schema").arg(schema);
        }
        command
    }

    fn inside_wsl(&self, arguments: &[String], schema: Option<&Path>) -> Command {
        let mut command = without_paid_keys("wsl.exe");
        command.args(["-e", "sh", "-lc"]);
        if let Some(schema) = schema {
            let script = "unset ANTHROPIC_API_KEY CODEX_API_KEY; cd \"${TMPDIR:-/tmp}\" && schema=$(wslpath -a \"$1\") && shift && exec \"$@\" --output-schema \"$schema\"";
            let schema = schema.to_string_lossy().replace('\\', "/");
            command.args([script, "sh", &schema]);
        } else {
            command.args([
                "unset ANTHROPIC_API_KEY CODEX_API_KEY; cd \"${TMPDIR:-/tmp}\" && exec \"$@\"",
                "sh",
            ]);
        }
        command.arg(self.name()).args(arguments);
        command
    }

    async fn launch(
        &self,
        arguments: &[String],
        schema: Option<&Path>,
        text: &str,
    ) -> Result<String, AiError> {
        let output = match run(self.native(arguments, schema), text).await {
            Err(error) if error.kind() == ErrorKind::NotFound && cfg!(windows) => {
                run(self.inside_wsl(arguments, schema), text).await
            }
            Err(error) if error.kind() == ErrorKind::NotFound && cfg!(target_os = "macos") => {
                run(self.inside_login_shell(arguments, schema), text).await
            }
            result => result,
        }
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => AiError::Unavailable,
            ErrorKind::TimedOut => AiError::Timeout,
            _ => AiError::Protocol(error.to_string()),
        })?;
        if output.status.code() == Some(127) {
            return Err(AiError::Unavailable);
        }
        let printed = String::from_utf8_lossy(&output.stdout);
        if printed.trim().is_empty() {
            return Err(failure(&String::from_utf8_lossy(&output.stderr)));
        }
        Ok(printed.into_owned())
    }

    pub async fn models(&self) -> Result<Vec<String>, AiError> {
        match self.program {
            PlanProgram::Claude => Ok(CLAUDE_ALIASES.map(str::to_owned).into()),
            PlanProgram::Codex => {
                let arguments = ["debug", "models"].map(str::to_owned);
                let printed = self.launch(&arguments, None, "").await?;
                let catalog: Catalog =
                    serde_json::from_str(&printed).map_err(|error| unreadable(&error))?;
                Ok(catalog
                    .models
                    .into_iter()
                    .filter(|model| model.visibility == "list")
                    .map(|model| model.slug)
                    .collect())
            }
        }
    }

    async fn ask(&self, session: Option<&str>, text: &str) -> Result<Answer, AiError> {
        let broken = |error: std::io::Error| AiError::Protocol(error.to_string());
        let arguments = self.arguments(session);
        let schema = match self.program {
            PlanProgram::Claude => None,
            PlanProgram::Codex => {
                let path = std::env::temp_dir().join("video-editor-reply-schema.json");
                std::fs::write(&path, reply_schema().to_string()).map_err(broken)?;
                Some(path)
            }
        };
        let printed = self.launch(&arguments, schema.as_deref(), text).await?;
        match self.program {
            PlanProgram::Claude => claude_answer(&printed),
            PlanProgram::Codex => codex_answer(&printed),
        }
    }
}

async fn run(mut command: Command, input: &str) -> std::io::Result<Output> {
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdin = child.stdin.take();
    let work = async {
        let send = async {
            if let Some(mut stdin) = stdin
                && let Err(error) = stdin.write_all(input.as_bytes()).await
            {
                tracing::debug!(%error, "the program closed its input early");
            }
        };
        tokio::join!(child.wait_with_output(), send).0
    };
    tokio::time::timeout(TIMEOUT, work)
        .await
        .map_err(|_| std::io::Error::from(ErrorKind::TimedOut))?
}

#[async_trait]
impl AiProvider for Plan {
    fn model(&self) -> &str {
        if self.model.is_empty() {
            self.name()
        } else {
            &self.model
        }
    }

    fn is_remote(&self) -> bool {
        true
    }

    async fn converse(&self, request: &ChatRequest) -> Result<AssistantTurn, AiError> {
        let (session, text) = prompt(request);
        turn(self.ask(session.as_deref(), &text).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::ToolResult;

    fn request() -> ChatRequest {
        ChatRequest {
            system: "Edit videos.".into(),
            tools: vec![ToolSpec {
                name: "add_clip".into(),
                description: "Adds a clip.".into(),
                input_schema: json!({"type": "object"}),
            }],
            messages: vec![ChatMessage::User("Hola".into())],
        }
    }

    #[test]
    fn later_messages_resume_the_session_and_send_only_what_is_new() {
        let output = json!({
            "is_error": false, "session_id": "s1", "result": "",
            "structured_output": {"message": "", "calls": [
                {"name": "add_clip", "arguments": "{\"asset\":\"a1\"}"},
            ]},
            "usage": {"input_tokens": 2, "cache_read_input_tokens": 90, "output_tokens": 7},
        });
        let mut request = request();
        let (session, first) = prompt(&request);
        assert_eq!(session, None);
        assert!(first.contains("Edit videos.") && first.contains("add_clip"));

        let turn = turn(claude_answer(&output.to_string()).unwrap()).unwrap();
        assert_eq!(turn.calls[0].input["asset"], "a1");
        assert_eq!(turn.usage.input_tokens, 92);
        request.messages.push(ChatMessage::Assistant(turn));
        request
            .messages
            .push(ChatMessage::ToolResults(vec![ToolResult {
                call_id: "0".into(),
                name: "add_clip".into(),
                content: "done".into(),
                is_error: false,
            }]));
        let (session, next) = prompt(&request);
        assert_eq!(session.as_deref(), Some("s1"));
        assert!(next.contains("done") && !next.contains("Hola"));
    }

    #[test]
    fn a_plan_never_uses_a_key_that_is_billed_apart() {
        let plan = Plan::new(PlanProgram::Claude, String::new());
        for command in [
            plan.native(&[], None),
            plan.inside_login_shell(&[], None),
            plan.inside_wsl(&[], None),
        ] {
            let removed = |name: &str| {
                command
                    .as_std()
                    .get_envs()
                    .any(|(key, value)| key == name && value.is_none())
            };
            assert!(PAID_KEYS.iter().all(|name| removed(name)));
        }
        let script = |command: &Command| -> String {
            let arguments = command.as_std().get_args();
            arguments.map(|part| part.to_string_lossy()).collect()
        };
        for shell in [
            plan.inside_login_shell(&[], None),
            plan.inside_wsl(&[], None),
        ] {
            assert!(script(&shell).contains("unset ANTHROPIC_API_KEY CODEX_API_KEY"));
        }
    }

    #[test]
    fn codex_events_become_a_turn() {
        let reply = json!({"message": "", "calls": [{"name": "add_clip", "arguments": "{}"}]});
        let events = [
            json!({"type": "thread.started", "thread_id": "t1"}),
            json!({"type": "item.completed", "item": {"type": "agent_message", "text": reply.to_string()}}),
            json!({"type": "turn.completed", "usage": {"input_tokens": 5, "output_tokens": 3}}),
        ];
        let output = events.map(|event| event.to_string()).join("\n");
        let turn = turn(codex_answer(&output).unwrap()).unwrap();
        assert_eq!(turn.native["session"], "t1");
        assert_eq!(turn.calls[0].name, "add_clip");
        assert_eq!(turn.usage.output_tokens, 3);
    }

    #[test]
    fn an_expired_sign_in_a_missing_connection_and_a_spent_plan_are_told_apart() {
        let expired = json!({"type": "turn.failed", "error": {
            "message": "Your access token could not be refreshed. Please log out and sign in again.",
        }});
        assert!(matches!(
            codex_answer(&expired.to_string()),
            Err(AiError::Unauthorized)
        ));
        let signed_out = json!({"is_error": true, "result": "Not logged in · Please run /login"});
        assert!(matches!(
            claude_answer(&signed_out.to_string()),
            Err(AiError::Unauthorized)
        ));
        let unknown = json!({"is_error": true, "result":
            "There's an issue with the selected model (x). It may not exist or you may not have access to it. Run --model to pick a different model."});
        assert!(matches!(
            claude_answer(&unknown.to_string()),
            Err(AiError::UnknownModel)
        ));
        let offline =
            json!({"is_error": true, "result": "API Error: Unable to connect to API (ENOTFOUND)"});
        assert!(matches!(
            claude_answer(&offline.to_string()),
            Err(AiError::Unavailable)
        ));
        let offline = json!({"type": "turn.failed", "error": {
            "message": "stream disconnected before completion: error sending request for url (https://example.test)",
        }});
        assert!(matches!(
            codex_answer(&offline.to_string()),
            Err(AiError::Unavailable)
        ));
        let spent = json!({"is_error": true, "result": "You've hit your session limit"});
        assert!(matches!(
            claude_answer(&spent.to_string()),
            Err(AiError::RateLimited { .. })
        ));
    }
}
