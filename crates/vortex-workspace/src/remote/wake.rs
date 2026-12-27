//! When a chat has news for a person who is not looking at it, on this
//! machine or on a phone that has closed the app:
//! when an agent starts waiting for the person, and when a turn ends. What
//! happened before Vortex looked, and what is only going on again, is not news.

use vortex_remote::Wake;

/// What was last seen of a chat, so only a change is news.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Seen {
    asking: Option<String>,
    running: bool,
}

impl Seen {
    /// Whether the agent was asking something.
    pub(super) const fn asks(&self) -> bool {
        self.asking.is_some()
    }

    /// The state a chat is in as it is first looked at.
    pub(super) fn of(asking: Option<String>, running: bool) -> Self {
        Self { asking, running }
    }

    /// Takes in the chat's state and says what, if anything, is worth a wake:
    /// a request that is new, or a turn that has ended without one waiting.
    pub(super) fn change(&mut self, asking: Option<String>, running: bool) -> Option<Wake> {
        let new_request = asking.is_some() && asking != self.asking;
        let ended = self.running && !running && asking.is_none();
        *self = Self::of(asking, running);
        if new_request {
            Some(Wake::Ask)
        } else if ended {
            Some(Wake::Done)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_request_wakes_and_the_same_one_does_not() {
        let mut seen = Seen::of(None, true);
        assert_eq!(seen.change(Some("r1".to_owned()), true), Some(Wake::Ask));
        assert_eq!(
            seen.change(Some("r1".to_owned()), true),
            None,
            "the same request again"
        );
        assert_eq!(
            seen.change(Some("r2".to_owned()), true),
            Some(Wake::Ask),
            "another one"
        );
    }

    #[test]
    fn a_turn_that_ends_wakes_once() {
        let mut seen = Seen::of(None, false);
        assert_eq!(
            seen.change(None, true),
            None,
            "a turn that starts is not news"
        );
        assert_eq!(seen.change(None, true), None);
        assert_eq!(seen.change(None, false), Some(Wake::Done));
        assert_eq!(seen.change(None, false), None);
    }

    #[test]
    fn what_was_there_when_first_looked_at_is_not_news() {
        let mut asking = Seen::of(Some("r1".to_owned()), true);
        assert_eq!(
            asking.change(Some("r1".to_owned()), true),
            None,
            "a request already waiting"
        );
        let mut idle = Seen::of(None, false);
        assert_eq!(idle.change(None, false), None);
    }

    #[test]
    fn answering_a_request_does_not_wake_as_a_turn_ended() {
        let mut seen = Seen::of(Some("r1".to_owned()), true);
        assert_eq!(seen.change(None, true), None, "answered, the turn goes on");
        // A turn that stops while a request is open is the request's news, not its own.
        let mut open = Seen::of(None, true);
        assert_eq!(open.change(Some("r2".to_owned()), false), Some(Wake::Ask));
    }
}
