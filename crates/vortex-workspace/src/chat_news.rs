//! The system's notifications of a chat the user is not looking at: its
//! agent waits for an answer, or its turn ended.

use gpui_kit::{
    AnyWindowHandle, App, Entity, EntityId, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_chat::Standing;
use vortex_remote::Wake;
use vortex_settings::Notify;

use crate::chat_panel::{ChatPanel, tab_title};

/// Marks the notifications as the chats', each by its panel.
struct ChatNews;

/// Keeps what the system shows of `panel`, a chat of `window`, up with its
/// `news`, or with its question having been answered.
pub(crate) fn follow(
    news: Option<Wake>,
    answered: bool,
    panel: &Entity<ChatPanel>,
    window: AnyWindowHandle,
    cx: &mut App,
) {
    match news {
        Some(news) => tell(news, panel, window, cx),
        None if answered => take_back(panel.entity_id(), window, cx),
        None => {}
    }
}

/// Shows `news` of `panel`, a chat of `window`, if the settings want it.
fn tell(news: Wake, panel: &Entity<ChatPanel>, window: AnyWindowHandle, cx: &mut App) {
    let panel = panel.clone();
    // Deferred: the news comes while the window is being updated.
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            if wanted(news, &panel, window, cx) {
                window.push_notification(notification(news, &panel, cx), cx);
            }
        });
    });
}

/// Takes back what was shown of the chat in `panel`: its question has its
/// answer, or its tab closed.
pub(crate) fn take_back(panel: EntityId, window: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            window.remove_notification1::<ChatNews>(("chat", panel), cx);
        });
    });
}

fn wanted(news: Wake, panel: &Entity<ChatPanel>, window: &Window, cx: &App) -> bool {
    let panel = panel.read(cx);
    let chat = panel.settings(cx).chat;
    let when = match news {
        Wake::Ask => chat.notify_waiting,
        Wake::Done => chat.notify_finished,
    };
    match when {
        Notify::Never => false,
        Notify::InBackground => !(window.is_window_active() && panel.is_shown()),
        Notify::Always => true,
    }
}

fn notification(news: Wake, panel: &Entity<ChatPanel>, cx: &App) -> Notification {
    // The system may keep it for as long as Vortex runs.
    let shown = panel.downgrade();
    Notification::new()
        .id1::<ChatNews>(("chat", panel.entity_id()))
        .title(tab_title(panel.read(cx).chat().read(cx).title()))
        .message(says(news, panel.read(cx), cx))
        .system()
        .on_click(move |_, window, cx| {
            if let Some(shown) = shown.upgrade() {
                crate::windows::show_chat(&shown, window.window_handle(), cx);
            }
        })
}

fn says(news: Wake, panel: &ChatPanel, cx: &App) -> String {
    let facts = panel.chat().read(cx).remote_facts(cx);
    match (news, facts.standing) {
        (Wake::Ask, _) => panel
            .phone_ask(cx)
            .map_or_else(|| "Waiting for you".to_owned(), |(ask, _)| ask.title),
        (Wake::Done, Some(Standing::Failed)) => "Stopped with an error".to_owned(),
        (Wake::Done, Some(Standing::Limited)) => "Stopped at a usage limit".to_owned(),
        (Wake::Done, Some(Standing::SignedOut)) => "Stopped: signed out".to_owned(),
        (Wake::Done, None) if facts.said.is_empty() => "Finished".to_owned(),
        (Wake::Done, None) => format!("Finished: {}", facts.said),
    }
}
