//! A session the phone asks for starts in the project of the one it names,
//! or in a recent one unless that is off, and only on what is offered there.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use vortex_remote::{FromPhone, ToPhone};

use super::super::project::*;
use super::phone_pages::Phone;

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
    let close = FromPhone::CloseSession { session: from };
    hub.update(cx, |hub, cx| hub.handle(close, cx));
    cx.run_until_parked();
    assert_eq!(tabs(cx, window), 1);
    assert_eq!(hub.read_with(cx, |hub, _| hub.session_ids().len()), 1);
}

#[gpui_kit::test]
async fn a_recent_project_is_offered_and_started_in_unless_that_is_off(cx: &mut TestAppContext) {
    let dir = project();
    let phone = Phone::beside(cx, dir.path());
    let window = phone.window;
    let session = phone.session(cx);
    phone.asks(cx, FromPhone::Watch { session });
    let offered = |told| match told {
        ToPhone::Sessions {
            projects,
            harnesses,
            ..
        } => Some((projects, harnesses.len())),
        _ => None,
    };
    let (projects, harnesses) = phone.hears(cx, offered).await;
    assert_eq!((projects.len(), harnesses), (1, 1));
    let from = projects[0].id.clone();
    let start = |from: &str| FromPhone::NewSession {
        from: from.to_owned(),
        harness: "claude".into(),
        account: String::new(),
    };
    phone.asks(cx, start("project:/somewhere/else"));
    assert_eq!(tabs(cx, window), 1, "only what was offered");
    phone.asks(cx, start(&from));
    assert_eq!(tabs(cx, window), 2);
    phone
        .hub()
        .update(cx, |hub, cx| hub.set_starts_in_projects(false, cx))
        .expect("kept");
    let left = phone.hears(cx, move |told| {
        offered(told).filter(|(projects, _)| projects.is_empty())
    });
    left.await;
    phone.asks(cx, start(&from));
    assert_eq!(tabs(cx, window), 2, "the user keeps that to the computer");
}
