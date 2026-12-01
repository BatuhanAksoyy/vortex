//! A session the phone asks for starts in the project of the one it names,
//! and only on what that session offers.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use vortex_remote::FromPhone;

use super::super::project::*;

fn tabs(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle) -> usize {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all("chat-tab-title").len()
    })
    .expect("window")
}

#[gpui_kit::test]
fn a_session_the_phone_asks_for_opens_in_the_same_project(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    assert_eq!(tabs(cx, window), 1);
    let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
    let from = hub.read_with(cx, |hub, _| hub.session_ids()).remove(0);
    let ask = |harness: &str| FromPhone::NewSession {
        from: from.clone(),
        harness: harness.to_owned(),
        account: String::new(),
    };
    hub.update(cx, |hub, cx| {
        hub.handle(ask("a-harness-vortex-does-not-offer"), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        tabs(cx, window),
        1,
        "a harness that is not offered starts nothing"
    );
    let wrong = FromPhone::NewSession {
        from: from.clone(),
        harness: "claude".into(),
        account: "an-account-that-was-never-added".into(),
    };
    hub.update(cx, |hub, cx| hub.handle(wrong, cx));
    cx.run_until_parked();
    assert_eq!(tabs(cx, window), 1, "nor an account that was not added");
    hub.update(cx, |hub, cx| hub.handle(ask("claude"), cx));
    cx.run_until_parked();
    assert_eq!(tabs(cx, window), 2, "an offered one starts a session");
    assert_eq!(hub.read_with(cx, |hub, _| hub.session_ids().len()), 2);
}
