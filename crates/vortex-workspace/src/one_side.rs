//! What a page of the side panel shows while it is too narrow for its list
//! and what is picked from it side by side: one of the two, the whole width
//! of the page. Picking from the list goes to what was picked, and the panel
//! header's list button goes back.

use gpui_kit::{App, EntityId, IntoElement};

use crate::bar_commands::Room;

/// A list and lines of code beside it can both be read from this width on.
const BOTH_REMS: f32 = 30.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    List,
    Detail,
}

#[derive(Default)]
pub(crate) struct OneSide {
    room: Room,
    list_in_front: bool,
}

impl OneSide {
    pub fn measure(&self, view: EntityId) -> impl IntoElement + use<> {
        self.room.measure(view)
    }

    /// The side that has the page to itself; `None` with room for both.
    pub fn alone(&self, cx: &App) -> Option<Side> {
        self.room.under(BOTH_REMS, cx).then_some(self.front())
    }

    fn front(&self) -> Side {
        if self.list_in_front {
            Side::List
        } else {
            Side::Detail
        }
    }

    pub fn bring(&mut self, side: Side) {
        self.list_in_front = side == Side::List;
    }

    /// Goes to the other side; `false` with room for both, where there is
    /// none to go to.
    pub fn flip(&mut self, cx: &App) -> bool {
        let narrow = self.alone(cx).is_some();
        self.list_in_front ^= narrow;
        narrow
    }
}
