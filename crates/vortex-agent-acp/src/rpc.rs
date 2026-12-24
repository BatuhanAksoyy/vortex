//! JSON-RPC 2.0 messages, one per line.

use serde_json::{Value, json};

/// A message the agent wrote.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// The answer to one of Vortex's requests.
    Response {
        id: i64,
        result: Result<Value, Refusal>,
    },
    /// The agent asks Vortex, and waits for the answer.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
}

/// Why the agent refused a request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refusal {
    pub code: i64,
    pub message: String,
    /// What the agent knows of it beyond the message.
    pub data: Value,
}

impl Incoming {
    /// `None` for a line that is no JSON-RPC message.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let mut message: Value = serde_json::from_str(line).ok()?;
        let params = message
            .as_object_mut()?
            .remove("params")
            .unwrap_or(Value::Null);
        match (message.get("id").cloned(), message["method"].as_str()) {
            (Some(id), Some(method)) => Some(Self::Request {
                id,
                method: method.to_owned(),
                params,
            }),
            (None, Some(method)) => Some(Self::Notification {
                method: method.to_owned(),
                params,
            }),
            (Some(id), None) => Some(Self::Response {
                id: id.as_i64()?,
                result: result(&mut message),
            }),
            (None, None) => None,
        }
    }
}

fn result(message: &mut Value) -> Result<Value, Refusal> {
    match message.get("error") {
        Some(error) => Err(Refusal {
            code: error["code"].as_i64().unwrap_or_default(),
            message: error["message"]
                .as_str()
                .unwrap_or("the agent refused the request")
                .to_owned(),
            data: error["data"].clone(),
        }),
        None => Ok(message["result"].take()),
    }
}

#[must_use]
pub fn request(id: i64, method: &str, params: Value) -> Value {
    let mut message = json!({ "jsonrpc": "2.0", "id": id, "method": method });
    message["params"] = params;
    message
}

#[must_use]
pub fn notification(method: &str, params: Value) -> Value {
    let mut message = json!({ "jsonrpc": "2.0", "method": method });
    message["params"] = params;
    message
}

#[must_use]
pub fn response(id: Value, result: Value) -> Value {
    let mut message = json!({ "jsonrpc": "2.0" });
    message["id"] = id;
    message["result"] = result;
    message
}

/// What Vortex says of itself as a client: it reads and writes no files
/// and runs no terminals for the agent, which does both itself; it can put
/// the agent's questions to the user, and follows its subagents.
#[must_use]
pub fn initialize_params() -> Value {
    json!({
        "protocolVersion": 1,
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false,
            "elicitation": { "form": {} },
            "_meta": { "opencode/child-session-updates": true },
        },
        "clientInfo": { "name": "vortex", "title": "Vortex", "version": env!("CARGO_PKG_VERSION") },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Incoming, Refusal};

    #[test]
    fn messages_are_told_apart_by_id_and_method() {
        let answered =
            Incoming::parse(r#"{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn"}}"#);
        assert_eq!(
            answered,
            Some(Incoming::Response {
                id: 4,
                result: Ok(json!({ "stopReason": "end_turn" }))
            })
        );
        let refused =
            Incoming::parse(r#"{"jsonrpc":"2.0","id":5,"error":{"code":-1,"message":"busy"}}"#);
        assert_eq!(
            refused,
            Some(Incoming::Response {
                id: 5,
                result: Err(Refusal {
                    code: -1,
                    message: "busy".into(),
                    data: Value::Null,
                })
            })
        );
        let asked = Incoming::parse(
            r#"{"jsonrpc":"2.0","id":0,"method":"session/request_permission","params":{}}"#,
        );
        assert!(
            matches!(asked, Some(Incoming::Request { method, .. }) if method == "session/request_permission")
        );
        assert_eq!(Incoming::parse("not json"), None);
        assert_eq!(Incoming::parse("[]"), None);
    }
}
