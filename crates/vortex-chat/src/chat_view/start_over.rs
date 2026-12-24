//! Starting a new conversation in the same tab, which asks first when that
//! would stop the agent at work.

use gpui_kit::{Context, Window};

use super::{ChatEvent, ChatView};
use crate::{
    alert::{self, Choice},
    transcript::Status,
};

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
        let (here, tab) = (view.clone(), view);
        let start_here = Choice::new(
            "start-over-stop",
            "Stop and Start Over",
            move |window, cx| {
                let _ = here.update(cx, |this, cx| this.new_conversation(window, cx));
            },
        );
        let in_new_tab = Choice::new("start-over-tab", "Start in New Tab", move |_, cx| {
            let _ = tab.update(cx, |_, cx| cx.emit(ChatEvent::NewTab));
        });
        let choices = vec![
            start_here.danger(),
            Choice::cancel("start-over-cancel"),
            in_new_tab.main(),
        ];
        alert::ask(
            "Start a new conversation?",
            description,
            choices,
            window,
            cx,
        );
    }
}
