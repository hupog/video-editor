use async_trait::async_trait;
use domain::{
    AiCall, AiCallLog, AiError, AiOutcome, AiProvider, AiPurpose, AssistantTurn, ChatRequest,
    Connection, Usage,
};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub(crate) struct Recorded {
    pub(crate) provider: Arc<dyn AiProvider>,
    pub(crate) log: Arc<dyn AiCallLog>,
    pub(crate) purpose: AiPurpose,
    pub(crate) connection: Connection,
}

struct Pending<'a> {
    log: &'a dyn AiCallLog,
    call: AiCall,
    started: Instant,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.call.duration_ms = millis(self.started.elapsed().as_millis());
        if self.log.record_call(&self.call).is_err() {
            tracing::warn!("a call to the assistant was not noted");
        }
    }
}

fn millis(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn known(tokens: u64) -> Option<u64> {
    (tokens > 0).then_some(tokens)
}

impl Pending<'_> {
    fn finish(mut self, result: &Result<AssistantTurn, AiError>) {
        match result {
            Ok(turn) => {
                let Usage {
                    input_tokens,
                    output_tokens,
                } = turn.usage;
                self.call.outcome = AiOutcome::Answered;
                self.call.input_tokens = known(input_tokens);
                self.call.output_tokens = known(output_tokens);
            }
            Err(error) => self.call.outcome = error.into(),
        }
    }
}

#[async_trait]
impl AiProvider for Recorded {
    fn model(&self) -> &str {
        self.provider.model()
    }

    fn is_remote(&self) -> bool {
        self.provider.is_remote()
    }

    async fn converse(&self, request: &ChatRequest) -> Result<AssistantTurn, AiError> {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let pending = Pending {
            log: self.log.as_ref(),
            started: Instant::now(),
            call: AiCall {
                at_ms: millis(at.as_millis()),
                purpose: self.purpose,
                connection: self.connection,
                model: self.provider.model().into(),
                input_tokens: None,
                output_tokens: None,
                duration_ms: 0,
                outcome: AiOutcome::Interrupted,
            },
        };
        let result = self.provider.converse(request).await;
        pending.finish(&result);
        result
    }
}
