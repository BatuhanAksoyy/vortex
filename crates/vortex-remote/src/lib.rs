//! Watching and steering Vortex from a phone, through a relay that only
//! sees ciphertext. Pairing, encryption and the messages live here and know
//! nothing of the UI.

mod channel;
mod controls;
pub mod deploy;
pub mod invite;
mod outbox;
mod pairing;
pub mod pictures;
mod protocol;
mod store;
mod transport;
pub mod uploads;

pub use channel::{Channel, Side};
pub use outbox::{MAX_TEXT, Sent, earlier};
pub use pairing::{Invite, Pairing, relay_address};
pub use protocol::{
    AccountUsage, AgentRow, Answers, ChangedFile, Changes, Choice, Command, CommitInfo, Controls,
    Ended, Entry, EntryKind, EntryStatus, FromPhone, Harness, HarnessAccounts, Look, Meter,
    ModelChoice, PROTOCOL, PagePicture, Palette, PictureInfo, ProcessRow, ProjectChoice, Question,
    Session, SessionStatus, StartsOn, TerminalRow, ThemeChoice, ToPhone,
};
pub use store::{DEFAULT_RELAY, Saved};
pub use transport::{Event, Remote, Wake};
