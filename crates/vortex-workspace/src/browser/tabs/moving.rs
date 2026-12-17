//! Moving the tabs between their places, a window of their own among them.

use async_channel::Sender;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, Context, Window,
    assets::IconName as Lucide,
    component::{
        button::{Button, ButtonVariants as _},
        h_flex,
    },
};
use vortex_bridge::{Browse, Reply};
use vortex_chat::scale::ScaledButton as _;

use super::{BrowserEvent, BrowserTabs, Frame};

impl BrowserTabs {
    pub fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if self.frame != frame {
            self.frame = frame;
            cx.notify();
        }
    }

    pub fn is_detached(&self) -> bool {
        self.frame == Frame::Detached
    }

    /// Lives in `window` from now on.
    pub fn rehome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.home = window.window_handle();
        for tab in &self.tabs {
            tab.browser
                .update(cx, |browser, cx| browser.rehome(window, cx));
        }
    }

    /// Closes the tab the user sees; with the last one, the panel.
    pub fn close_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(number) = self.tabs.get(self.active).map(|tab| tab.number) else {
            return;
        };
        let last = self.tabs.len() == 1;
        self.close(number, window, cx);
        if last {
            cx.emit(BrowserEvent::Close);
        } else {
            self.focus_content(window, cx);
        }
    }

    /// The window the tabs live in, when it is not `window`.
    pub(super) fn elsewhere(&self, window: &Window) -> Option<AnyWindowHandle> {
        (self.home != window.window_handle()).then_some(self.home)
    }

    /// Serves the agent's call in the tabs' own window: what it opens has to
    /// be made there.
    pub(super) fn serve_in(
        home: AnyWindowHandle,
        request: Browse,
        reply: Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let served = cx.update_window(home, |_, window, cx| {
                let reply = reply.clone();
                this.update(cx, |this, cx| this.serve(request, reply, window, cx))
            });
            if !matches!(served, Ok(Ok(()))) {
                let _ = reply.try_send(Reply::failed("The browser's window closed."));
            }
        })
        .detach();
    }

    /// The buttons at the end of the tabs that move the panel.
    pub(super) fn frame_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (icon, tooltip) = if self.frame == Frame::Maximized {
            (Lucide::Minimize, "Restore the Browser")
        } else {
            (Lucide::Maximize, "Maximize the Browser")
        };
        let button = |id, icon, tooltip| {
            let button = Button::new(id).ghost();
            button.control_icon(icon).tooltip(tooltip)
        };
        h_flex()
            .gap_1()
            .when(self.frame != Frame::Detached, |this| {
                this.child(
                    button("browser-maximize", icon, tooltip)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowserEvent::Maximize))),
                )
                .child(
                    button(
                        "browser-detach",
                        Lucide::PictureInPicture2,
                        "Move to a Window of Its Own",
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowserEvent::Detach))),
                )
            })
    }
}
