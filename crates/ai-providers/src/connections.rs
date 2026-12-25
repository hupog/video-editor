use crate::{Claude, Ollama, Plan, PlanProgram};
use async_trait::async_trait;
use domain::{AiConnections, AiError, AiProvider, Connection, ModelChoice};
use std::sync::Arc;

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
