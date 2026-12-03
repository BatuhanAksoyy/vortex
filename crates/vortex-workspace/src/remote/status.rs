//! What remote control can say about itself, for the status bar and the
//! setup dialog.

impl Status {
    /// What the status bar says; nothing while remote control is off.
    #[must_use]
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::NoRelay => Some("Remote: set the relay address"),
            Self::Unpaired => Some("Remote: no phone paired"),
            Self::Failed => Some("Remote: cannot connect"),
            Self::Connecting => Some("Remote: connecting…"),
            Self::Unreachable => Some("Remote: cannot reach the relay, retrying"),
            Self::Online => Some("Remote: connected to the relay, no phone there"),
            Self::Phone => Some("Remote: connected to the relay, phone there"),
        }
    }
}

/// What the settings page and the status bar show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    /// On, but there is no valid relay address.
    NoRelay,
    /// On, but no phone is paired.
    Unpaired,
    /// Paired, and the connection could not even be started.
    Failed,
    Connecting,
    /// The relay did not answer, or the connection dropped; it retries.
    Unreachable,
    /// Connected to the relay, which has not told Vortex of a phone.
    Online,
    /// Connected, and the relay has told Vortex a phone is there.
    Phone,
}

impl Status {
    /// Whether the relay is reached.
    #[must_use]
    pub fn reached(self) -> bool {
        matches!(self, Self::Online | Self::Phone)
    }
}

impl Status {
    pub(super) fn of(enabled: bool, relay: bool, link: Link) -> Self {
        match (enabled, relay, link) {
            (false, ..) => Self::Off,
            (true, false, _) => Self::NoRelay,
            (true, true, Link::Unpaired) => Self::Unpaired,
            (true, true, Link::NotStarted) => Self::Failed,
            (true, true, Link::Connecting) => Self::Connecting,
            (true, true, Link::Retrying) => Self::Unreachable,
            (true, true, Link::Online) => Self::Online,
            (true, true, Link::Phone) => Self::Phone,
        }
    }
}

/// How far the connection to the relay has got.
#[derive(Clone, Copy)]
pub(super) enum Link {
    Unpaired,
    /// Paired, but the connection could not be started.
    NotStarted,
    Connecting,
    /// Was reached or tried, and is not now.
    Retrying,
    Online,
    Phone,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_names_what_is_missing_before_it_says_connecting() {
        let of = Status::of;
        assert_eq!(of(false, false, Link::Unpaired), Status::Off);
        assert_eq!(of(true, false, Link::NotStarted), Status::NoRelay);
        assert_eq!(of(true, true, Link::Unpaired), Status::Unpaired);
        assert_eq!(of(true, true, Link::NotStarted), Status::Failed);
        assert_eq!(of(true, true, Link::Connecting), Status::Connecting);
        assert_eq!(of(true, true, Link::Retrying), Status::Unreachable);
        assert_eq!(of(true, true, Link::Online), Status::Online);
        assert_eq!(of(true, true, Link::Phone), Status::Phone);
        assert!(
            Status::Phone.reached() && Status::Online.reached() && !Status::Unreachable.reached()
        );
    }
}
