//! What the agent tells of its server and its context, and of a turn that
//! did not end well.

use std::time::{Duration, SystemTime};

use jiff::Timestamp;
use serde_json::Value;
use vortex_agent::{AgentEvent, Compaction, Limited, Retry, RetryCause, TurnOutcome, Usage};

use crate::{rpc::Refusal, translate::Translator};

/// The answer to a prompt that the plan's or the model's quota refuses.
const QUOTA_SPENT: i64 = -32003;

impl Translator {
    /// `OpenCode`'s own news of a session, each under a key of its own.
    pub(crate) fn on_info(&self, meta: &Value) -> Vec<AgentEvent> {
        // The key with nothing under it says that the wait is over.
        let retry = meta.get("opencode/retry").filter(|retry| retry.is_object());
        let retry = retry.map(|retry| AgentEvent::Retrying(waits(retry)));
        let compaction = meta.get("opencode/compaction").map(|it| self.compacts(it));
        let compaction = compaction.into_iter().flatten();
        retry.into_iter().chain(compaction).collect()
    }

    fn compacts(&self, compaction: &Value) -> Vec<AgentEvent> {
        match compaction["status"].as_str() {
            Some("started") => vec![AgentEvent::Compacting(true)],
            Some("completed") => {
                let context = self.context.as_ref();
                vec![
                    AgentEvent::Compacting(false),
                    AgentEvent::Compacted(Compaction {
                        automatic: compaction["reason"] == "auto",
                        before: context.map_or(0, |context| context.used_tokens),
                        after: None,
                    }),
                ]
            }
            Some("failed") => {
                let why = compaction["error"]["message"].as_str();
                let why = why.map(|why| AgentEvent::Note(format!("{why}.")));
                let failed = [AgentEvent::Compacting(false), AgentEvent::CompactFailed];
                failed.into_iter().chain(why).collect()
            }
            _ => Vec::new(),
        }
    }
}

fn waits(retry: &Value) -> Retry {
    let error = &retry["error"];
    let status = error["status"].as_u64().and_then(|it| it.try_into().ok());
    // The attempt told is the one to come.
    let attempt = retry["attempt"].as_u64().and_then(|it| it.try_into().ok());
    let at = retry["nextRetryAt"].as_str();
    Retry {
        cause: RetryCause::of_status(status),
        attempt: u32::max(attempt.unwrap_or(2), 2) - 1,
        of: None,
        at: at
            .and_then(|at| at.parse::<Timestamp>().ok())
            .map(SystemTime::from),
    }
}

/// How the turn that was answered with `result` ended.
pub fn outcome(result: Result<Value, Refusal>) -> TurnOutcome {
    match result {
        Ok(result) => match result["stopReason"].as_str() {
            Some("cancelled") => TurnOutcome::Interrupted,
            Some("refusal") => failed("The model refused to answer."),
            Some("max_tokens") => failed(CUT_OFF),
            Some("max_turn_requests") => failed("The turn took all the steps it may take."),
            _ => TurnOutcome::Completed,
        },
        Err(refusal) if refusal.data["errorName"] == "output-limit" => failed(CUT_OFF),
        Err(refusal) => {
            let message = refusal.message;
            let words = message.strip_prefix("Internal error: ").unwrap_or(&message);
            failed(words)
        }
    }
}

const CUT_OFF: &str = "The answer was cut off at the model's length limit.";

fn failed(why: &str) -> TurnOutcome {
    TurnOutcome::Failed(why.to_owned())
}

/// The limit a refused prompt told of, when it also says when it ends. One
/// that does not is only told: nothing would say that messages go again.
pub fn limit(result: &Result<Value, Refusal>, now: SystemTime) -> Option<Usage> {
    let refusal = result.as_ref().err()?;
    let wait = refusal.data["retryAfterMs"].as_u64()?;
    (refusal.code == QUOTA_SPENT).then(|| Usage {
        limited: Some(Limited {
            until: now.checked_add(Duration::from_millis(wait)),
        }),
        ..Usage::default()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_turn_that_was_cut_off_says_so() {
        for result in [
            Ok(json!({ "stopReason": "max_tokens" })),
            Err(Refusal {
                data: json!({ "errorName": "output-limit" }),
                ..Refusal::default()
            }),
        ] {
            assert_eq!(outcome(result), failed(CUT_OFF));
        }
        let refused = Refusal {
            message: "Internal error: No such model".into(),
            ..Refusal::default()
        };
        assert_eq!(outcome(Err(refused)), failed("No such model"));
        let ended = Ok(json!({ "stopReason": "end_turn" }));
        assert_eq!(outcome(ended), TurnOutcome::Completed);
    }

    #[test]
    fn a_spent_quota_limits_only_until_a_time_that_is_told() {
        let spent = |data: Value| {
            let refusal = Refusal {
                code: QUOTA_SPENT,
                message: "Spent".into(),
                data,
            };
            limit(&Err(refusal), SystemTime::UNIX_EPOCH)
        };
        let until = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
        let limited = spent(json!({ "retryAfterMs": 60_000 })).and_then(|usage| usage.limited);
        assert_eq!(limited, Some(Limited { until: Some(until) }));
        assert_eq!(spent(json!({})), None);
    }
}
