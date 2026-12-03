//! An invitation's course, apart from any connection: each way it can go or
//! end is plain data, tried without a relay.

use vortex_remote::{
    Invite,
    invite::{self, Claim},
};

/// Where an invitation is, for the dialog to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The code is out, and nobody has opened it.
    Open,
    /// A phone is in the room, and has not asked yet.
    Scanned,
    /// A phone asks, under a name it chose itself, and both screens show `code`.
    Asked {
        name: String,
        code: String,
    },
    /// Allowed; waiting for that phone to come back with what it was given.
    Allowed,
    Ended(End),
}

/// How an invitation ended without a phone paired.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Expired,
    Denied,
    /// Another socket took Vortex's place in the room.
    Replaced,
    /// A second phone came into the room after the first.
    SecondPhone,
    /// The phone allowed did not come with its grant in time.
    NoPhone,
    NotSaved(String),
}

impl End {
    /// What the dialog tells the user.
    #[must_use]
    pub fn says(&self) -> String {
        match self {
            Self::Expired => "The invitation ran out.".to_owned(),
            Self::Denied => "You did not allow that phone.".to_owned(),
            Self::Replaced => "Someone else took the invitation's place on the relay, so it was closed.".to_owned(),
            Self::SecondPhone => "A second phone opened the invitation, so it was closed. If you did not do that, someone else has the code.".to_owned(),
            Self::NoPhone => "The phone you allowed did not connect. Your earlier phone is still paired.".to_owned(),
            Self::NotSaved(error) => format!("The pairing could not be saved: {error}"),
        }
    }
}

/// An invitation's course, apart from any connection.
#[derive(Debug)]
pub(in crate::remote) struct Machine {
    phase: Phase,
    /// Whether a phone has been told of on this connection to the relay: the
    /// first is the one that was there, and a second is someone else.
    joined_here: bool,
    nonce: [u8; invite::NONCE_BYTES],
}

impl Machine {
    pub(in crate::remote) fn new() -> Self {
        Self {
            phase: Phase::Open,
            joined_here: false,
            nonce: [0; invite::NONCE_BYTES],
        }
    }

    pub(in crate::remote) fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Whether the invitation can still be used, or be allowed.
    pub(in crate::remote) fn live(&self) -> bool {
        !matches!(self.phase, Phase::Ended(_))
    }

    fn end(&mut self, end: End) {
        if self.live() {
            self.phase = Phase::Ended(end);
        }
    }

    /// Vortex's connection to the relay was made, again after a drop. The
    /// relay then says whether a phone is already in the room, which is not a
    /// new phone.
    pub(in crate::remote) fn connected(&mut self) {
        self.joined_here = false;
    }

    /// The relay says a phone is in the room. The first on a connection is
    /// the one there; a second on the same connection is no retry of the
    /// first's, so whoever knows the code could be there.
    pub(in crate::remote) fn joined(&mut self) {
        if !self.joined_here {
            self.joined_here = true;
            if self.phase == Phase::Open {
                self.phase = Phase::Scanned;
            }
            return;
        }
        if self.live() {
            self.end(End::SecondPhone);
        }
    }

    /// A phone asked. Only the first request is heard.
    pub(in crate::remote) fn claimed(&mut self, invite: &Invite, claim: &Claim) {
        if !matches!(self.phase, Phase::Open | Phase::Scanned) {
            return;
        }
        let Claim::PairClaim { name, nonce } = claim;
        let Ok(nonce) = invite::parse_nonce(nonce) else {
            return;
        };
        let Ok(code) = invite::code(invite, &nonce) else {
            return;
        };
        self.nonce = nonce;
        self.phase = Phase::Asked {
            name: invite::clean_name(name),
            code,
        };
    }

    /// The user allowed the phone that asked; its nonce, to seal the grant to.
    pub(in crate::remote) fn allow(&mut self) -> Option<[u8; invite::NONCE_BYTES]> {
        matches!(self.phase, Phase::Asked { .. }).then(|| {
            self.phase = Phase::Allowed;
            self.nonce
        })
    }

    pub(in crate::remote) fn deny(&mut self) {
        if matches!(self.phase, Phase::Asked { .. }) {
            self.end(End::Denied);
        }
    }

    /// Time ran out; an invitation already allowed has done its work.
    pub(in crate::remote) fn expire(&mut self) {
        if !matches!(self.phase, Phase::Allowed) {
            self.end(End::Expired);
        }
    }

    pub(in crate::remote) fn replaced(&mut self) {
        if !matches!(self.phase, Phase::Allowed) {
            self.end(End::Replaced);
        }
    }

    pub(in crate::remote) fn no_phone(&mut self) {
        if matches!(self.phase, Phase::Allowed) {
            self.phase = Phase::Ended(End::NoPhone);
        }
    }

    pub(in crate::remote) fn not_saved(&mut self, error: String) {
        self.phase = Phase::Ended(End::NotSaved(error));
    }
}
