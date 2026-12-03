//! A harness's usual sign-in: the one its CLI uses where no account is added.

use serde::{Deserialize, Serialize};

use crate::{CLAUDE, CODEX};

/// Who a harness's usual sign-in last turned out to be, which only a
/// session running with it can tell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsualSignIn {
    pub email: String,
    #[serde(default)]
    pub plan: String,
}

/// The id a harness's usual sign-in is listed and its usage kept under;
/// no added account has one like it.
#[must_use]
pub fn usual_id(agent: &str) -> String {
    format!("usual-{agent}")
}

pub(crate) fn is_usual(id: &str) -> bool {
    [CLAUDE, CODEX].iter().any(|agent| usual_id(agent) == id)
}
