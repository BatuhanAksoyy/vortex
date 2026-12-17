//! Where the browser and the terminal sit around the chats. Each has a place
//! of its own in the settings and opens on its own, so both may be open.
//! Panels on the chats' left and right run the window's full height, those
//! under the chats sit under the chats only, and two panels in one place
//! share it: stacked on a side, side by side below.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, Pixels, Window,
    component::{
        ActiveTheme,
        resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
    },
    div, px,
};
use vortex_settings::BrowserPlace;

use super::{
    Workspace,
    side::{MIN_WIDTH, share},
};
use crate::{
    config,
    side_panel::{Aside, MAX_BAR},
};

/// Lower, the panel's page or the chats cannot be used.
const MIN_HEIGHT: f32 = 200.;

impl Workspace {
    /// Where `aside` sits.
    fn place_of(&self, aside: Aside, cx: &App) -> BrowserPlace {
        let layout = &config::window_settings(self.shown_root.as_deref(), cx).layout;
        match aside {
            Aside::Browser => layout.browser,
            Aside::Terminal => layout.terminal,
        }
    }

    /// The panel's view, if it is open and has one.
    fn view_of(&self, aside: Aside) -> Option<AnyElement> {
        if !self.side_panel.is_open(aside) {
            return None;
        }
        match aside {
            // Drawn in its own window.
            Aside::Browser if self.browser_detached() => None,
            Aside::Browser => self.browser().cloned().map(IntoElement::into_any_element),
            // Drawn under each chat instead; a view drawn twice would
            // report its focus twice.
            Aside::Terminal if self.terminals_under_chats() => None,
            Aside::Terminal => self.terminal().map(IntoElement::into_any_element),
        }
    }

    /// The open panels in `place`, the browser first.
    fn open_in(&self, place: BrowserPlace, cx: &App) -> Vec<AnyElement> {
        [Aside::Browser, Aside::Terminal]
            .into_iter()
            .filter(|aside| self.place_of(*aside, cx) == place)
            .filter_map(|aside| self.view_of(aside))
            .collect()
    }

    /// How many panels are open on a side of the chats, which the side panel
    /// and each other must leave the chats room beside.
    pub(super) fn sides_open(&self, cx: &App) -> u8 {
        [Aside::Browser, Aside::Terminal]
            .into_iter()
            .filter(|aside| self.side_panel.is_open(*aside))
            .filter(|aside| *aside != Aside::Browser || !self.browser_detached())
            .filter(|aside| self.place_of(*aside, cx) != BrowserPlace::Bottom)
            .map(|_| 1)
            .sum()
    }

    /// The chats with the panels that are open around them.
    pub(super) fn render_chats(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let mut centre = self.dock.clone().into_any_element();
        if let Some(group) = self.group(BrowserPlace::Bottom, cx) {
            centre = self.under_chats(centre, group, window, cx);
        }
        let left = self.group(BrowserPlace::Left, cx);
        let right = self.group(BrowserPlace::Right, cx);
        if left.is_none() && right.is_none() {
            return centre;
        }
        self.beside_chats(centre, (left, right), window, cx)
    }

    /// The panels of `place` as one block, with the border toward the chats.
    fn group(&self, place: BrowserPlace, cx: &Context<Self>) -> Option<AnyElement> {
        let mut open = self.open_in(place, cx);
        let split = |mut panels: Vec<AnyElement>| -> AnyElement {
            let (first, second) = (panels.remove(0), panels.remove(0));
            let id = format!("asides-{place:?}");
            let state = if place == BrowserPlace::Bottom {
                h_resizable(id)
            } else {
                v_resizable(id)
            };
            state
                .child(resizable_panel().child(first))
                .child(resizable_panel().child(second))
                .into_any_element()
        };
        let body = match open.len() {
            0 => return None,
            1 => open.remove(0),
            _ => split(open),
        };
        Some(
            div()
                .size_full()
                .border_color(cx.theme().border)
                .when(place == BrowserPlace::Bottom, gpui_kit::Styled::border_t_1)
                .when(place == BrowserPlace::Left, gpui_kit::Styled::border_r_1)
                .when(place == BrowserPlace::Right, gpui_kit::Styled::border_l_1)
                .child(body)
                .into_any_element(),
        )
    }

    fn under_chats(
        &self,
        chats: AnyElement,
        group: AnyElement,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let resized = move |state: &Entity<ResizableState>, _: &mut Window, cx: &mut App| {
            let height = state.read(cx).sizes().get(1).copied().map(f32::from);
            let _ = this.update(cx, |this, cx| {
                this.side_panel.aside_bottom = height;
                this.save_side_panel(cx);
            });
        };
        v_resizable("chats-over-asides")
            .child(
                resizable_panel()
                    .size_range(px(MIN_HEIGHT)..Pixels::MAX)
                    .child(chats),
            )
            .child(
                resizable_panel()
                    .size(self.aside_height(window))
                    .fixed()
                    .size_range(px(MIN_HEIGHT)..Pixels::MAX)
                    .child(group),
            )
            .on_resize(resized)
            .into_any_element()
    }

    fn beside_chats(
        &self,
        chats: AnyElement,
        (left, right): (Option<AnyElement>, Option<AnyElement>),
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (left_width, right_width) =
            self.aside_widths(left.is_some(), right.is_some(), window, cx);
        let (has_left, has_right) = (left.is_some(), right.is_some());
        let this = cx.entity().downgrade();
        let resized = move |state: &Entity<ResizableState>, _: &mut Window, cx: &mut App| {
            let sizes: Vec<f32> = state
                .read(cx)
                .sizes()
                .iter()
                .copied()
                .map(f32::from)
                .collect();
            let _ = this.update(cx, |this, cx| {
                this.keep_widths(&sizes, has_left, has_right, cx);
            });
        };
        let fixed = |element: AnyElement, width: Pixels| {
            resizable_panel()
                .size(width)
                .fixed()
                .size_range(px(MIN_WIDTH)..Pixels::MAX)
                .child(element)
        };
        // Named by which panels there are, so the sizes of another set do not
        // land on these.
        let id = format!("chats-with-asides-{has_left}-{has_right}");
        // `children` would replace the panels added before it.
        h_resizable(id)
            .when_some(left, |group, left| group.child(fixed(left, left_width)))
            .child(
                resizable_panel()
                    .size_range(px(MIN_WIDTH)..Pixels::MAX)
                    .child(chats),
            )
            .when_some(right, |group, right| group.child(fixed(right, right_width)))
            .on_resize(resized)
            .into_any_element()
    }

    /// Keeps the widths a drag left the left and right panels with: the
    /// first size is the left panel's, the last the right panel's.
    fn keep_widths(&mut self, sizes: &[f32], left: bool, right: bool, cx: &mut Context<Self>) {
        if left {
            self.side_panel.aside_left = sizes.first().copied();
        }
        if right {
            self.side_panel.aside_right = sizes.last().copied();
        }
        self.save_side_panel(cx);
    }

    pub(super) fn aside_height(&self, window: &Window) -> Pixels {
        let height = window.viewport_size().height;
        let kept = self.side_panel.aside_bottom.map_or(height * 0.4, px);
        kept.min(height - px(MIN_HEIGHT * 2.)).max(px(MIN_HEIGHT))
    }

    /// The widths of the left and right panels, held so that the chats keep
    /// their least width beside the side panel and both of them.
    fn aside_widths(&self, left: bool, right: bool, window: &Window, cx: &App) -> (Pixels, Pixels) {
        let side = if self.side_open() {
            self.side_width(window, cx)
        } else {
            px(0.)
        };
        let room = window.viewport_size().width - side - px(MIN_WIDTH + MAX_BAR);
        let kept = |width: Option<f32>, present: bool| {
            let want = share(width, px(0.), window);
            if present { want } else { px(0.) }
        };
        let (mut one, mut two) = (
            kept(self.side_panel.aside_left, left),
            kept(self.side_panel.aside_right, right),
        );
        if one + two > room {
            let scale = (room / (one + two)).max(0.);
            (one, two) = (one * scale, two * scale);
        }
        let least = px(MIN_WIDTH);
        (
            if left { one.max(least) } else { one },
            if right { two.max(least) } else { two },
        )
    }
}
