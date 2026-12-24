//! What an agent says while its server does not answer it.

use std::time::SystemTime;

/// The agent waits to ask its server again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    pub cause: RetryCause,
    /// Counted from 1.
    pub attempt: u32,
    /// After how many it gives up, when it says.
    pub of: Option<u32>,
    /// When it asks again, when it says.
    pub at: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryCause {
    /// The server has too much to do.
    Busy,
    /// Too many requests came from this account.
    RateLimit,
    /// The server did not take the account's sign-in.
    SignIn,
    /// No answer came at all.
    Connection,
    /// The server failed.
    Server,
}

impl RetryCause {
    /// What an answer with HTTP `status` means; none is no answer.
    #[must_use]
    pub fn of_status(status: Option<u16>) -> Self {
        match status {
            None => Self::Connection,
            Some(401 | 403) => Self::SignIn,
            Some(429) => Self::RateLimit,
            Some(503 | 529) => Self::Busy,
            Some(_) => Self::Server,
        }
    }
}
