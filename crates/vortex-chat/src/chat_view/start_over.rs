//! Starting a new conversation in the same tab, which asks first when that
//! would stop the agent at work.

use gpui_kit::{
    ClickEvent, Context, ParentElement as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
    },
};

use super::{ChatEvent, ChatView};
use crate::transcript::Status;

impl ChatView {
    pub(super) fn ask_new_conversation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.status() != Status::Running {
            self.new_conversation(window, cx);
            return;
        }
        let waits = self.waiting().next().is_some();
        let description = if waits {
            "The agent is still working. Starting over here stops it, and the messages waiting \
             to be sent go back to the message box. In a new tab, this one goes on."
        } else {
            "The agent is still working. Starting over here stops it. In a new tab, this one \
             goes on."
        };
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (here, tab) = (view.clone(), view.clone());
            let start_here = move |_: &ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                window.close_dialog(cx);
                let _ = here.update(cx, |this, cx| this.new_conversation(window, cx));
            };
            let in_new_tab = move |_: &ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                window.close_dialog(cx);
                let _ = tab.update(cx, |_, cx| cx.emit(ChatEvent::NewTab));
            };
            alert
                .title("Start a new conversation?")
                .description(description)
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("start-over-stop")
                                .danger()
                                .label("Stop and Start Over")
                                .on_click(start_here),
                        )
                        .child(
                            Button::new("start-over-cancel")
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("start-over-tab")
                                .primary()
                                .label("Start in New Tab")
                                .on_click(in_new_tab),
                        ),
                )
        });
    }
}
