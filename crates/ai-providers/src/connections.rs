use crate::{Claude, Ollama, Plan, PlanProgram};
use async_trait::async_trait;
use domain::{AiConnections, AiError, AiProvider, Connection, ModelChoice};
use std::sync::Arc;

pub const LOCAL_MODEL: &str = "gemma4:12b";

pub struct Connections {
    ollama_url: String,
    default: Option<ModelChoice>,
}

impl Connections {
    pub const fn new(ollama_url: String, default: Option<ModelChoice>) -> Self {
        Self {
            ollama_url,
            default,
        }
    }
}

fn recommended_first(mut models: Vec<String>) -> Vec<String> {
    models.retain(|model| !model.contains("embed"));
    models.sort_by_key(|model| model != LOCAL_MODEL);
    models
}

fn names(models: &[&str]) -> Vec<String> {
    models.iter().map(ToString::to_string).collect()
}

#[async_trait]
impl AiConnections for Connections {
    fn default_choice(&self) -> Option<ModelChoice> {
        self.default.clone()
    }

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
        Ok(match connection {
            Connection::Local => {
                let ollama = Ollama::new(&self.ollama_url, String::new())?;
                recommended_first(ollama.installed().await?)
            }
            Connection::ClaudePlan => names(&["sonnet", "opus", "haiku"]),
            Connection::ChatGptPlan => names(&["gpt-5.6-terra", "gpt-5.6-sol", "gpt-5.6-luna"]),
            Connection::ClaudeKey => {
                names(&["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"])
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_measured_model_is_offered_first() {
        let installed = names(&["other:9b", "qwen3-embedding:0.6b", LOCAL_MODEL]);
        assert_eq!(recommended_first(installed), [LOCAL_MODEL, "other:9b"]);
    }
}
