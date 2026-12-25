//! The bar over a session's browser: a tab for each page, whose session it
//! is, and the buttons at its end.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, Pixels, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme, ElementExt as _, IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
        tab::{Tab, TabBar},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_chat::{ChatView, scale::ScaledButton as _};

use super::{BrowserEvent, BrowserTab, BrowserTabs, Frame};
use crate::{chat_panel::tab_title, tab_width::tab_width};

/// The session's name stops here, leaving the tabs room.
const SESSION_WIDTH: f32 = 160.;
/// What the buttons at the bar's end take.
const BUTTONS_WIDTH: f32 = 150.;

/// How the tabs stand to the other sessions' in the panel they share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    /// They make way when the user goes to another session.
    Free,
    /// They stay whichever session the user is in.
    Pinned,
    /// They stayed as the session the user is in has none.
    Other,
}

impl BrowserTabs {
    /// Names `chat`, whose title may change, as the session these belong to.
    pub fn belong_to(&mut self, chat: &Entity<ChatView>, cx: &mut Context<Self>) {
        let watch = cx.observe(chat, |_, _, cx| cx.notify());
        self.session = Some((chat.clone(), watch));
    }

    pub fn set_pin(&mut self, pin: Option<Pin>, cx: &mut Context<Self>) {
        if self.pin != pin {
            self.pin = pin;
            cx.notify();
        }
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> TabBar {
        // Not laid out yet, it has no width.
        let room = if self.width == px(0.) {
            Pixels::MAX
        } else {
            self.width - px(BUTTONS_WIDTH)
        };
        let width = tab_width(self.tabs.len(), room);
        let tabs: Vec<Tab> = (self.tabs.iter())
            .map(|tab| tab_of(tab, width, cx))
            .collect();
        let used = width * f32::from(u16::try_from(tabs.len()).unwrap_or(u16::MAX));
        let new = Button::new("browser-new-tab")
            .ghost()
            .control_icon(Lucide::Plus)
            .tooltip("New Tab")
            .on_click(cx.listener(|this, _, window, cx| {
                this.open(window, cx);
                this.focus_content(window, cx);
            }));
        TabBar::new("browser-tabs")
            .max_width(width)
            .track_scroll(&self.strip)
            .menu(used > room)
            .selected_index(self.active)
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                this.select(*index, window, cx);
                this.focus_content(window, cx);
            }))
            .children(tabs)
            .suffix(
                h_flex()
                    .px_2()
                    .gap_1()
                    .child(new)
                    .children(self.pin_button(cx))
                    .child(self.frame_buttons(cx)),
            )
    }

    fn pin_button(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let pinned = self.pin.filter(|_| self.frame == Frame::Docked)? == Pin::Pinned;
        let tooltip = if pinned {
            "Follow the Session You Are In"
        } else {
            "Keep This Browser in View"
        };
        Some(
            Button::new("browser-pin")
                .ghost()
                .control_icon(Lucide::Pin)
                .selected(pinned)
                .tooltip(tooltip)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowserEvent::Pin))),
        )
    }

    /// Whose browser it is, while it could be another session's.
    fn session_line(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let pin = self.pin.filter(|_| self.frame != Frame::Detached)?;
        if pin == Pin::Free {
            return None;
        }
        let (chat, _) = self.session.as_ref()?;
        let title = tab_title(chat.read(cx).title());
        let caption: SharedString = format!("Session: {title}").into();
        let theme = cx.theme();
        let own = Button::new("browser-own")
            .ghost()
            .row_labelled(Lucide::Globe, "Browser of This Session")
            .tooltip("Show the one of the session you are in")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowserEvent::Own)));
        let line = h_flex()
            .flex_none()
            .h_7()
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .id("browser-session")
                    .test_support()
                    .aria_label(caption.clone())
                    .flex_1()
                    .min_w(px(SESSION_WIDTH / 2.))
                    .truncate()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(caption),
            )
            .child(own);
        Some(line.into_any_element())
    }

    /// The panel was laid out this wide.
    fn fit(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            self.strip.scroll_to_item(self.active);
            cx.notify();
        }
    }
}

fn tab_of(tab: &BrowserTab, width: Pixels, cx: &mut Context<BrowserTabs>) -> Tab {
    let number = tab.number;
    let label: SharedString = tab.browser.read(cx).label().into();
    let tip = label.clone();
    Tab::new()
        .w(width)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .label(label)
        .suffix(
            Button::new(("browser-close-tab", number))
                .ghost()
                .row_icon(IconName::Close)
                .tooltip("Close Tab")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    // The last one leaves an empty tab for the agent's sake;
                    // to the user, closing it is closing the panel.
                    let last = this.tabs.len() == 1;
                    this.close(number, window, cx);
                    if last {
                        cx.emit(BrowserEvent::Close);
                    } else {
                        this.focus_content(window, cx);
                    }
                })),
        )
}

impl Render for BrowserTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab_bar = self.tab_bar(cx);
        let view = cx.weak_entity();
        v_flex()
            .id("browser-tabs-panel")
            .test_support()
            .size_full()
            .on_prepaint(move |bounds, _, cx| {
                let (view, width) = (view.clone(), bounds.size.width);
                // Later: a frame being drawn cannot ask for another.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| this.fit(width, cx));
                });
            })
            .child(tab_bar)
            .children(self.session_line(cx))
            .children(self.active().cloned())
    }
}
