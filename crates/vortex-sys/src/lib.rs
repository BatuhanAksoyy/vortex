//! What differs between the systems Vortex runs on when it starts, finds or
//! asks about processes and names paths, so the other crates need no
//! platform code of their own. The one crate where `unsafe` may be written.
//! No UI dependencies.

mod login;
mod path;
#[cfg(windows)]
mod pipes;
mod process;

pub use login::through_login_shell;
pub use path::{canonical, find_program, native, slashed, tidied};
#[cfg(windows)]
pub use pipes::ChildPipes;
pub use process::{NoConsole, alive, end};
