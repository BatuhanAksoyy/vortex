//! Agents spoken to over the Agent Client Protocol (ACP): JSON-RPC 2.0 on
//! the agent's stdio, translated into `vortex-agent`'s session model. The
//! first is `OpenCode` (`opencode acp`).
//!
//! The protocol's extensions differ between agents and are not stable.
//! Every shape read here is covered by a captured fixture under
//! `tests/fixtures/`.

mod client;
mod config;
mod content;
mod history;
mod install;
mod providers;
mod rpc;
mod session;
mod translate;
mod updates;

pub use install::OpenCodeCli;
pub use session::OpenCodeBackend;
pub use translate::{Start, Step, Translator};
