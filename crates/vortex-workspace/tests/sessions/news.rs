//! The system's notifications of a session out of sight.

use gpui_kit::{AnyWindowHandle, SystemNotificationResponse, TestAppContext, VisualTestContext};

use super::marks::{asked, run, send, update};
use super::open;
use crate::common::Stored;

/// What the notifications shown so far say, each after its title.
fn shown(cx: &TestAppContext) -> Vec<String> {
    let shown = cx.shown_system_notifications().into_iter();
    shown
        .map(|it| format!("{}: {}", it.title, it.body))
        .collect()
}

/// A window whose program the system knows, without which it shows nothing.
fn known(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(|cx| cx.set_app_identity("vortex.tests", "Vortex"));
    open(cx, Stored::default())
}

#[gpui_kit::test]
fn a_session_in_front_of_the_user_tells_the_system_nothing(cx: &mut TestAppContext) {
    let window = known(cx);
    update(cx, window, |window, _| window.activate_window());
    send(cx, window, "ask:first");
    assert!(asked(cx, window));
    assert_eq!(shown(cx), [""; 0]);
}

#[gpui_kit::test]
fn a_session_that_waits_unseen_is_told_of_and_a_click_leads_to_it(cx: &mut TestAppContext) {
    let window = known(cx);
    // The user works in another program.
    VisualTestContext::from_window(window, cx).deactivate_window();
    send(cx, window, "ask:first");
    let told = shown(cx);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("ask:first: "), "{told:?}");
    run(cx, window, "New session");
    assert!(!asked(cx, window), "another session is shown");
    let tag = cx.shown_system_notifications()[0].tag.clone();
    cx.simulate_system_notification_response(SystemNotificationResponse {
        tag,
        action_id: None,
    });
    cx.run_until_parked();
    assert!(asked(cx, window), "its session is shown");
}
