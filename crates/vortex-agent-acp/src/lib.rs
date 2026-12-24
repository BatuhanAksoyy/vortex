//! Agents spoken to over the Agent Client Protocol (ACP): JSON-RPC 2.0 on
//! the agent's stdio, translated into `vortex-agent`'s session model. They
//! are `OpenCode` (`opencode acp`) and Antigravity (`agy acp`).
//!
//! The protocol's extensions differ between agents and are not stable.
//! Every shape read here is covered by a captured fixture under
//! `tests/fixtures/`.

mod agent;
mod client;
mod config;
mod content;
mod history;
mod install;
mod patch;
mod providers;
mod questions;
mod rpc;
mod session;
mod subagents;
mod tools;
mod translate;
mod trouble;
mod updates;
mod usage;

pub use agent::Agent;
pub use install::AcpCli;
pub use session::AcpBackend;
pub use translate::{Start, Step, Translator};
