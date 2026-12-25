//! A conversation's row: whose it is, its name and what was found in it.

use std::{collections::HashSet, path::Path, time::SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, SharedString, TestSupportExt as _, Window,
    component::{ActiveTheme as _, h_flex, menu::ContextMenuExt as _, v_flex},
    div,
};
use vortex_agent::PastSession;
use vortex_chat::scale::ScaledText as _;

use super::{ConversationPicker, menu};
use crate::{
    harness_mark::harness_mark,
    session_list::{Elsewhere, stamp},
};

impl ConversationPicker {
    /// Whether the conversations are of more than one harness.
    pub(super) fn of_several(&self, cx: &App) -> bool {
        let own = self.sessions.read(cx).sessions().iter();
        let kept = self.kept.iter().map(|kept| &kept.session);
        let agents: HashSet<_> = own.chain(kept).map(|session| session.agent).collect();
        agents.len() > 1
    }

    /// One held in a `worktree`, given by its folder and branch, says which.
    pub(super) fn row(
        &self,
        session: &PastSession,
        worktree: Option<(&Path, &str)>,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let now = SystemTime::now();
        let current = self.current.as_deref() == Some(session.id.as_str());
        let running = self.sessions.read(cx).is_running(&session.id);
        let hover = theme.secondary.opacity(0.5);
        let held = menu::Held {
            session: session.clone(),
            folder: worktree.map(|(folder, _)| folder.to_path_buf()),
        };
        let aside = |text: String| div().flex_none().text_caption().child(text);
        let branch = worktree.map(|(_, branch)| branch.to_owned());
        let branch = branch.map(|branch| aside(branch).text_color(theme.muted_foreground));
        let leaving = self.leaving(session, now);
        let leaving = leaving.map(|said| aside(said).text_color(theme.warning));
        let line = h_flex()
            .w_full()
            .gap_2()
            .children(self.chosen_box(&held, cx))
            .children(
                self.several
                    .then(|| harness_mark("conversation-harness", session.agent, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(session.title.clone()),
            )
            .children(leaving)
            .children(branch)
            .child(stamp(
                session,
                running,
                elsewhere(session, window, cx),
                now,
                cx,
            ));
        v_flex()
            .id(SharedString::from(format!("conversation-{}", session.id)))
            .test_support()
            .aria_label(SharedString::from(session.title.clone()))
            .flex_none()
            .px_2()
            .py_1p5()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .when(current, |this| {
                this.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
            })
            .on_click({
                let held = held.clone();
                cx.listener(move |this, event, window, cx| this.click(&held, event, window, cx))
            })
            .child(line)
            .children(self.told_in(session, cx))
            .context_menu(menu::of(cx.weak_entity(), held))
            .into_any_element()
    }
}

/// Who else than this window has it open.
fn elsewhere(session: &PastSession, window: &Window, cx: &App) -> Option<Elsewhere> {
    let this = window.window_handle();
    if crate::windows::showing_elsewhere(&session.id, this, cx).is_some() {
        Some(Elsewhere::Window)
    } else {
        session.open_elsewhere.then_some(Elsewhere::Program)
    }
}
