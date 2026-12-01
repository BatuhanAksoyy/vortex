//! Watching and steering Vortex from a phone, through a relay that only
//! sees ciphertext. Pairing, encryption and the messages live here and know
//! nothing of the UI.

mod channel;
pub mod deploy;
mod outbox;
mod pairing;
mod protocol;
mod store;
mod transport;

pub use channel::{Channel, Side};
pub use outbox::{MAX_TEXT, Sent};
pub use pairing::{Pairing, relay_address};
pub use protocol::{
    Entry, EntryKind, FromPhone, PROTOCOL, Palette, Session, SessionStatus, ToPhone,
};
pub use store::{DEFAULT_RELAY, Saved};
pub use transport::{Event, Remote};
