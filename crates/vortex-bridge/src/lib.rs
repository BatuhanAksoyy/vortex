//! Vortex's tools for agents, served over MCP. The agent starts `vortex mcp`,
//! which speaks MCP on its standard streams and hands every line on to the
//! running Vortex over a local socket; no port is opened. Each chat gets a
//! token of its own, which tells Vortex which chat a call is from: whose
//! browser it drives, whose changes it commits, whose terminals it runs
//! commands in, whose project's settings it changes, or beside which chat it
//! shows the user something. The same kind of socket tells a second start of
//! Vortex about the one that runs. No UI dependencies.

mod bridge;
mod browse;
mod browser_tools;
mod instance;
mod mcp;
mod relay;
mod settings_tools;
mod socket;
mod tab_tools;
mod terminal_tools;
mod tools;
mod window_tools;

pub use bridge::{Bridge, Call};
pub use browse::{Answer, Browse, Go, Question, Shot, View, WIDTHS};
pub use instance::{Claim, Instance, Start};
pub use relay::relay;
pub use settings_tools::{SettingsCall, SettingsScope};
pub use socket::Stream;
pub use tab_tools::{TabAction, Tabs};
pub use terminal_tools::TerminalCall;
pub use tools::{Content, Reply, Request};
pub use window_tools::WindowCall;

/// Where `vortex mcp` finds Vortex, and who it speaks for.
const SOCKET_VAR: &str = "VORTEX_BRIDGE";
const TOKEN_VAR: &str = "VORTEX_BRIDGE_TOKEN";
/// The server's name, which the agent puts before its tools'.
pub const SERVER_NAME: &str = "vortex";
