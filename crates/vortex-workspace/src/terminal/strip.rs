//! The bar over a session's terminals: a tab for each, and the buttons at
//! its end.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Pixels, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Disableable as _, ElementExt as _, IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
        tab::{Tab, TabBar},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_chat::scale::ScaledButton as _;

use super::{TerminalTabs, TerminalTabsEvent, moving, tab};
use crate::{chat_panel::tab_title, commands::FindInTerminal, tab_width::tab_width};

/// The session's name stops here, leaving the tabs room.
const SESSION_WIDTH: f32 = 180.;
/// What the buttons at the bar's end take.
const BUTTONS_WIDTH: f32 = 160.;

impl TerminalTabs {
    fn tab_bar(&self, cx: &mut Context<Self>) -> TabBar {
        // Not laid out yet, it has no width.
        let room = if self.width == px(0.) {
            Pixels::MAX
        } else {
            self.width - px(BUTTONS_WIDTH)
        };
        let width = tab_width(self.tabs.len(), room);
        let active = self.tabs.get(self.active);
        let tabs: Vec<Tab> = (self.tabs.iter())
            .map(|panel| {
                let beside = active != Some(panel) && self.shown.contains(panel);
                tab::tab(panel, width, beside, cx)
            })
            .collect();
        let used = width * f32::from(u16::try_from(tabs.len()).unwrap_or(u16::MAX));
        // The session's name gives way to the tabs.
        let session = (used + px(SESSION_WIDTH) <= room).then(|| self.session_name(cx));
        TabBar::new("terminal-tabs")
            .max_width(width)
            .track_scroll(&self.strip)
            .menu(used > room)
            .selected_index(self.active)
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                this.activate(*index, window, cx);
            }))
            .children(tabs)
            .suffix(
                h_flex()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .children(session.flatten())
                    .child(self.buttons(cx)),
            )
    }

    fn buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let new = Button::new("terminal-new")
            .ghost()
            .control_icon(Lucide::Plus)
            .tooltip("New terminal")
            .on_click(cx.listener(|this, _, window, cx| this.new_tab(window, cx)));
        let split = Button::new("terminal-split")
            .ghost()
            .control_icon(Lucide::Columns2)
            .disabled(!self.can_split())
            .tooltip(if self.can_split() {
                "Split terminal"
            } else {
                "No room for one more side by side"
            })
            .on_click(cx.listener(|this, _, window, cx| this.split(window, cx)));
        let find = Button::new("terminal-search")
            .ghost()
            .control_icon(Lucide::Search)
            .tooltip_with_action("Find in terminal", &FindInTerminal, None)
            .on_click(cx.listener(|this, _, window, cx| this.find(window, cx)));
        let close = Button::new("terminal-close")
            .ghost()
            .control_icon(IconName::Close)
            .tooltip("Close panel")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TerminalTabsEvent::Close)));
        h_flex()
            .gap_1()
            .child(find)
            .child(new)
            .child(split)
            .child(close)
    }

    /// Plain caption in the bar's end, not among the tabs: it is not
    /// something to click.
    fn session_name(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (chat, _) = self.session.as_ref()?;
        let title = tab_title(chat.read(cx).title());
        let caption: SharedString = format!("Session: {title}").into();
        Some(
            div()
                .id("terminal-session")
                .test_support()
                .min_w_0()
                .max_w(px(SESSION_WIDTH))
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(caption.clone())
                .tooltip(move |window, cx| Tooltip::new(caption.clone()).build(window, cx)),
        )
    }

    /// The panel was laid out this wide.
    fn fit(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            self.reveal_active();
            cx.notify();
        }
    }
}

impl Render for TerminalTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // What ended in view was seen to end.
        for shown in &self.shown {
            shown.update(cx, |shown, _| shown.work.look());
        }
        let tab_bar = self.tab_bar(cx);
        let view = cx.weak_entity();
        let theme = cx.theme();
        let content = self.render_split(cx);
        let root = v_flex().id("terminal");
        moving::landing(root, cx)
            .test_support()
            .aria_label("Terminal")
            .size_full()
            .on_prepaint(move |bounds, _, cx| {
                let (view, width) = (view.clone(), bounds.size.width);
                // Later: a frame being drawn cannot ask for another.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| this.fit(width, cx));
                });
            })
            .bg(theme.background)
            .child(tab_bar)
            .child(div().flex_1().min_h_0().children(content))
    }
}
