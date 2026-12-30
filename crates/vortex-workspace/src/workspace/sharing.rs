//! How the side panel, the panels on the chats' left and right and the
//! chats share the window's width.

use gpui_kit::{App, Pixels, Window, px};
use vortex_settings::BrowserPlace;

use super::{
    Workspace,
    side::{MIN_WIDTH, share},
};
use crate::side_panel::MAX_BAR;

/// What each panel takes; nothing for one that is not there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Widths {
    pub side: Pixels,
    pub left: Pixels,
    pub right: Pixels,
    /// The least of the chats and of a panel beside them.
    pub least: Pixels,
    /// The least of the side panel, which a list alone can have less of.
    pub side_least: Pixels,
    /// What is left over beside the chats' least width.
    spare: Pixels,
}

impl Widths {
    /// As wide as a panel of width `now` may be dragged: the chats keep
    /// their least width, and the other panels theirs of now.
    pub fn most(&self, now: Pixels) -> Pixels {
        now + self.spare
    }
}

impl Workspace {
    /// As wide as the user left each. Where the window has not the room,
    /// each gives up its share of what is missing, and in one too narrow for
    /// all of them at their least, no one is pushed out of it.
    pub(super) fn widths(&self, window: &Window, cx: &App) -> Widths {
        let aside = |place, kept| {
            let there = self.open_in(place, cx).then(|| share(kept, px(0.), window));
            there.map(|wanted| (wanted, px(MIN_WIDTH)))
        };
        let panels = [
            self.side_open().then(|| self.side_wanted(window, cx)),
            aside(BrowserPlace::Left, self.side_panel.aside_left),
            aside(BrowserPlace::Right, self.side_panel.aside_right),
        ];
        let open = panels.iter().flatten().count();
        let window = window.viewport_size().width - px(MAX_BAR);
        let even = window / f32::from(u8::try_from(open + 1).unwrap_or(u8::MAX));
        let panels = panels.map(|it| it.map(|(wanted, least)| (wanted, least.min(even))));
        let least = px(MIN_WIDTH).min(even);
        let room = window - least;
        let [side, left, right] = shared(panels, room);
        Widths {
            side,
            left,
            right,
            least,
            side_least: panels[0].map_or(least, |(_, least)| least),
            spare: (room - side - left - right).max(px(0.)),
        }
    }
}

/// The widths of `panels`, each wanted and least, in `room`.
fn shared(panels: [Option<(Pixels, Pixels)>; 3], room: Pixels) -> [Pixels; 3] {
    let none = px(0.);
    let sizes = panels.map(|panel| {
        let (wanted, least) = panel.unwrap_or((none, none));
        (wanted.max(least), least)
    });
    let sum = |of: fn(&(Pixels, Pixels)) -> Pixels| {
        sizes.iter().map(of).fold(none, |sum, size| sum + size)
    };
    let (wanted, least) = (sum(|size| size.0), sum(|size| size.1));
    if wanted <= room || wanted <= least {
        return sizes.map(|size| size.0);
    }
    // Of what each has over its least.
    let kept = ((room - least) / (wanted - least)).max(0.);
    sizes.map(|(wanted, least)| least + (wanted - least) * kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(wanted: [f32; 3], room: f32) -> [f32; 3] {
        let panels = wanted.map(|wanted| (wanted > 0.).then(|| (px(wanted), px(280.))));
        shared(panels, px(room)).map(f32::from)
    }

    #[test]
    fn panels_keep_their_widths_where_there_is_room() {
        assert_eq!(widths([672., 0., 672.], 1400.), [672., 0., 672.]);
        assert_eq!(widths([100., 0., 0.], 900.), [280., 0., 0.], "at least");
    }

    #[test]
    fn a_narrower_window_takes_from_each() {
        assert_eq!(widths([672., 0., 672.], 960.), [480., 0., 480.]);
        let [side, _, browser] = widths([400., 0., 800.], 900.);
        assert!(side > 280. && browser > side, "{side} {browser}");
        assert!((side + browser - 900.).abs() < 0.1);
        assert_eq!(widths([500., 0., 500.], 300.), [280., 0., 280.], "no less");
    }
}
