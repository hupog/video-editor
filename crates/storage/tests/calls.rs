#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{AiCall, AiCallLog, AiOutcome, AiPurpose, Connection};
use storage::SqliteRepository;

#[test]
fn the_latest_calls_are_kept_newest_first() {
    let storage = SqliteRepository::in_memory().unwrap();
    for at_ms in 0..205 {
        let call = AiCall {
            at_ms,
            purpose: AiPurpose::Draft,
            connection: Connection::Local,
            model: "gemma".into(),
            input_tokens: Some(3),
            output_tokens: None,
            duration_ms: 1200,
            outcome: AiOutcome::Answered,
        };
        storage.record_call(&call).unwrap();
    }
    let calls = storage.calls().unwrap();
    assert_eq!(calls.len(), 200);
    assert_eq!((calls[0].at_ms, calls[199].at_ms), (204, 5));
    assert_eq!(calls[0].output_tokens, None);
}
