//! The composer: the message box and its strip of mode menu, model menu,
//! effort menu, skills and hooks buttons, prompt cache button, context
//! meter and send/stop button.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Context, Focusable, Hsla, SharedString, TestSupportExt, WeakEntity, Window,
    component::{
        ActiveTheme, Icon, IconName,
        button::{Button, ButtonVariants},
        h_flex,
        input::{OutdentInline, Textarea},
        menu::{DropdownMenu, PopupMenuItem},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_agent::PermissionMode;

use super::ChatView;
use crate::look::Spot;
use crate::{
    agent_state::{self, MENU_MODES},
    scale::{ScaledButton as _, ScaledIcon as _, ScaledText as _},
    spinner,
};

pub(super) const MENU_WIDTH: f32 = 280.;

impl ChatView {
    pub(super) fn render_composer(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let focused = self.composer.read(cx).focus_handle(cx).is_focused(window);
        let view = cx.entity().downgrade();
        let strip = self.strip(cx);
        let paste_view = view.clone();
        let menu = self
            .render_model_picker(cx)
            .or_else(|| self.render_slash_menu(cx))
            .or_else(|| self.render_mentions(cx));
        let theme = cx.theme();
        v_flex()
            .relative()
            .rounded(theme.radius * 2.)
            .border_1()
            .border_color(if focused {
                spinner::accent(cx)
            } else {
                theme.border
            })
            .bg(theme.background)
            .capture_action(cx.listener(Self::on_outdent))
            .capture_action(cx.listener(Self::on_menu_up))
            .capture_action(cx.listener(Self::on_menu_down))
            .capture_action(cx.listener(Self::on_menu_tab))
            .capture_action(cx.listener(Self::on_menu_enter))
            .capture_action(cx.listener(Self::on_menu_escape))
            .children(menu)
            .children(self.render_attachments(cx))
            .child(
                div()
                    .id("chat-composer")
                    .test_support()
                    .px_1()
                    .pt_1()
                    .child(Textarea::new(&self.composer).appearance(false).on_paste(
                        move |item, _, cx| {
                            paste_view
                                .update(cx, |view, cx| view.paste(item, cx))
                                .unwrap_or(false)
                        },
                    )),
            )
            .child(strip)
            .into_any_element()
    }

    fn strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choices = self.render_spot(Spot::BottomStart, cx);
        // Wraps, so in a narrow chat the end's buttons and the send button
        // move to a line of their own instead of covering the start's.
        h_flex()
            .flex_wrap()
            .items_end()
            .gap_1()
            .pl_2()
            .pr_1p5()
            .py_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(choices)
            .child(
                h_flex()
                    .ml_auto()
                    .max_w_full()
                    .min_w_0()
                    .items_end()
                    .gap_1()
                    .child(self.render_spot(Spot::BottomEnd, cx))
                    .child(div().flex_none().child(self.action_button(cx))),
            )
    }

    /// Shift+Tab cycles the mode, as in the CLI. The text box binds it to
    /// outdent, so the action is taken in the capture phase, before it.
    fn on_outdent(&mut self, _: &OutdentInline, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_mode(cx);
        cx.stop_propagation();
    }

    /// A tooltip that names the value too when the button shows no words.
    pub(super) fn said_when_compact(&self, value: &str, what: &str) -> String {
        if self.fit.is_compact() {
            format!("{value} · {what}")
        } else {
            what.to_owned()
        }
    }

    pub(super) fn mode_menu(&self, view: &WeakEntity<Self>) -> impl IntoElement {
        let current = self.agent.mode();
        let (label, _) = agent_state::mode_words(self.backend.as_ref(), current);
        let backend = self.backend.clone();
        let view = view.clone();
        Button::new("chat-mode")
            .ghost()
            .control_fitted(
                Icon::new(gpui_kit::assets::IconName::Pencil),
                label,
                self.fit.is_compact(),
            )
            .tooltip(self.said_when_compact(label, "Change mode (Shift+Tab)"))
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                MENU_MODES
                    .into_iter()
                    .chain([PermissionMode::BypassPermissions])
                    .filter(|mode| backend.supports_mode(*mode))
                    .fold(menu.min_w(px(MENU_WIDTH)), |menu, mode| {
                        let words = agent_state::mode_words(backend.as_ref(), mode);
                        menu.item(mode_item(mode, words, mode == current, &view))
                    })
            })
    }

    fn action_button(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.can_stop(cx) {
            let gray = cx.theme().muted_foreground;
            round_button("chat-stop", IconName::Square, "Stop (Escape)", gray, cx)
                .on_click(cx.listener(|this, _, window, cx| this.interrupt(window, cx)))
                .into_any_element()
        } else if self.is_limited() {
            let gray = cx.theme().muted;
            round_button("chat-send", IconName::ArrowUp, "Send", gray, cx).into_any_element()
        } else {
            let says = format!("Send ({})", self.sending_key());
            round_button(
                "chat-send",
                IconName::ArrowUp,
                says,
                spinner::accent(cx),
                cx,
            )
            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)))
            .into_any_element()
        }
    }
}

fn mode_item(
    mode: PermissionMode,
    (name, description): (&'static str, &'static str),
    checked: bool,
    view: &WeakEntity<ChatView>,
) -> PopupMenuItem {
    let view = view.clone();
    let id = SharedString::from(format!("chat-mode-{mode:?}"));
    PopupMenuItem::element(move |_, cx| {
        option_row(
            id.clone(),
            name.into(),
            description.into(),
            cx.theme().muted_foreground,
        )
    })
    .checked(checked)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |view, cx| view.choose_mode(mode, window, cx));
    })
}

/// A menu option: its name over a one-line description.
pub(super) fn option_row(
    id: SharedString,
    name: SharedString,
    description: SharedString,
    muted: Hsla,
) -> impl IntoElement {
    v_flex()
        .id(id)
        .test_support()
        .aria_label(name.clone())
        .py_1()
        .child(name)
        .when(!description.is_empty(), |this| {
            this.child(div().text_caption().text_color(muted).child(description))
        })
}

fn round_button(
    id: &'static str,
    icon: IconName,
    says: impl Into<SharedString>,
    background: Hsla,
    cx: &Context<ChatView>,
) -> impl StatefulInteractiveElement + IntoElement {
    let says = says.into();
    div()
        .id(id)
        .test_support()
        .aria_label(says.clone())
        .tooltip(move |window, cx| Tooltip::new(says.clone()).build(window, cx))
        .flex()
        .items_center()
        .justify_center()
        .size_7()
        .rounded(cx.theme().radius)
        .bg(background)
        .cursor_pointer()
        .child(
            Icon::new(icon)
                .in_control()
                .text_color(crate::contrast::text_on(background, gpui_kit::white())),
        )
}
