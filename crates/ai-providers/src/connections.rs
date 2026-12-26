use crate::{Claude, Ollama, Plan, PlanProgram};
use async_trait::async_trait;
use domain::{AiConnections, AiError, AiProvider, Connection, ModelChoice};
use std::sync::Arc;

const LIGHT_CLAUDE_PLAN: &str = "haiku";
const LIGHT_CLAUDE_KEY: &str = "claude-haiku-5-5";

pub struct Connections {
    ollama_url: String,
}

impl Connections {
    pub const fn new(ollama_url: String) -> Self {
        Self { ollama_url }
    }
}

#[async_trait]
impl AiConnections for Connections {
    fn connect(&self, choice: &ModelChoice) -> Result<Arc<dyn AiProvider>, AiError> {
        let model = choice.model.clone();
        Ok(match choice.connection {
            Connection::Local => Arc::new(Ollama::new(&self.ollama_url, model)?),
            Connection::ClaudePlan => Arc::new(Plan::new(PlanProgram::Claude, model)),
            Connection::ChatGptPlan => Arc::new(Plan::new(PlanProgram::Codex, model)),
            Connection::ClaudeKey => Arc::new(Claude::from_env(model)?),
        })
    }

    fn lighter(&self, mut choice: ModelChoice) -> ModelChoice {
        match choice.connection {
            Connection::ClaudePlan => choice.model = LIGHT_CLAUDE_PLAN.into(),
            Connection::ClaudeKey => choice.model = LIGHT_CLAUDE_KEY.into(),
            Connection::Local | Connection::ChatGptPlan => {}
        }
        choice
    }

    async fn models(&self, connection: Connection) -> Result<Vec<String>, AiError> {
        let plan = |program| Plan::new(program, String::new());
        match connection {
            Connection::Local => {
                Ollama::new(&self.ollama_url, String::new())?
                    .installed()
                    .await
            }
            Connection::ClaudePlan => plan(PlanProgram::Claude).models().await,
            Connection::ChatGptPlan => plan(PlanProgram::Codex).models().await,
            Connection::ClaudeKey => Claude::available().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_connections_with_a_known_light_model_change_it() {
        let connections = Connections::new("http://localhost".into());
        let lighter = |connection| {
            let model = "big".into();
            connections.lighter(ModelChoice { connection, model }).model
        };
        assert_eq!(lighter(Connection::ClaudePlan), LIGHT_CLAUDE_PLAN);
        assert_eq!(lighter(Connection::ClaudeKey), LIGHT_CLAUDE_KEY);
        assert_eq!(lighter(Connection::Local), "big");
        assert_eq!(lighter(Connection::ChatGptPlan), "big");
    }
}
