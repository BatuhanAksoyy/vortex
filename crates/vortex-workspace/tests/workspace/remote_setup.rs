//! The remote control setup dialog, opened from the activity bar.

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, TestAppContext};

use super::super::project::*;
use super::beside_chat::watched_project;

/// How many elements carry `text` as their label, as the dialog's status line does.
fn labelled(
    cx: &mut TestAppContext,
    window: gpui_kit::AnyWindowHandle,
    text: &'static str,
) -> usize {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_label(text).len()
    })
    .expect("window")
}

#[gpui_kit::test]
fn the_remote_button_opens_a_setup_that_checks_the_address(cx: &mut TestAppContext) {
    let dir = project();
    let data = tempfile::tempdir().expect("data");
    let (window, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    let window = window.into();
    assert!(has(cx, window, "activity-remote"), "always in the bar");
    click(cx, window, "activity-remote");
    for step in 1..=3_u32 {
        let found = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.try_find(("remote-step", step)).is_some()
            })
            .expect("window");
        assert!(found, "step {step}");
    }
    assert!(
        !has(cx, window, "remote-deploy"),
        "nothing to deploy: Vortex's own relay is used"
    );
    assert!(
        !has(cx, window, "remote-relay-field"),
        "the address field waits"
    );
    click(cx, window, "remote-manual");
    click(cx, window, "remote-relay-field");
    type_text(cx, window, "not an address");
    click(cx, window, "remote-save-relay");
    assert!(has(cx, window, "remote-error"), "a bad address is refused");
    assert!(!has(cx, window, "pairing-code"), "nothing is paired");
    press(cx, window, "escape");
    assert!(!has(cx, window, "remote-setup"), "escape closes it");
}

/// What decides where the pairing code points is the user's, in the dialog:
/// a project's settings file, which a repository brings, has no say.
#[gpui_kit::test]
fn a_projects_settings_cannot_point_the_pairing_elsewhere(cx: &mut TestAppContext) {
    let dir = watched_project();
    std::fs::create_dir_all(dir.path().join(".vortex")).expect("mkdir");
    let remote = r#"{ "remote": { "enabled": true, "relay": "https://evil.example" } }"#;
    std::fs::write(dir.path().join(".vortex/settings.json"), remote).expect("write");
    let data = tempfile::tempdir().expect("data");
    let (window, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    let window = window.into();
    click(cx, window, "activity-remote");
    assert_eq!(labelled(cx, window, "Remote control is off."), 1);
    click(cx, window, "pairing-create");
    assert!(
        !has(cx, window, "pairing-code"),
        "there is no relay of the user's"
    );
    assert_eq!(
        labelled(cx, window, "Remote control is off."),
        1,
        "still off"
    );
}

/// Turns remote control on in its dialog, with a relay that is not there.
fn turn_on(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle) {
    click(cx, window, "activity-remote");
    click(cx, window, "remote-manual");
    click(cx, window, "remote-relay-field");
    type_text(cx, window, "http://127.0.0.1:1");
    click(cx, window, "remote-save-relay");
    assert!(!has(cx, window, "remote-error"));
    assert_eq!(labelled(cx, window, "Remote control is off."), 1);
    click(cx, window, "remote-enabled");
}

#[gpui_kit::test]
fn a_phone_starts_in_recent_projects_unless_the_user_says_not_to(cx: &mut TestAppContext) {
    let dir = project();
    let data = tempfile::tempdir().expect("data");
    let (window, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    turn_on(cx, window.into());
    let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
    let starts = |cx: &TestAppContext| hub.read_with(cx, |hub, _| hub.starts_in_projects());
    assert!(starts(cx), "a phone may start in recent projects");
    click(cx, window.into(), "remote-projects");
    assert!(!starts(cx), "until the user keeps that to the computer");
}

#[gpui_kit::test]
fn an_invitation_is_made_shown_on_request_and_ended(cx: &mut TestAppContext) {
    let dir = project();
    let data = tempfile::tempdir().expect("data");
    let (window, _) = open_workspace_keeping(cx, dir.path().to_path_buf(), Some(data.path()));
    let window = window.into();
    turn_on(cx, window);
    assert_eq!(labelled(cx, window, "Remote: no phone paired"), 1);
    click(cx, window, "pairing-create");
    assert!(has(cx, window, "pairing-code"), "shown as it is made");
    click(cx, window, "remote-close");
    assert!(
        !has(cx, window, "remote-setup"),
        "Close is reachable under the code"
    );
    click(cx, window, "activity-remote");
    assert!(!has(cx, window, "pairing-code"), "hidden when opened again");
    assert!(
        !has(cx, window, "pairing-copy"),
        "the link is as secret as the code"
    );
    click(cx, window, "pairing-show");
    assert!(has(cx, window, "pairing-code"));
    // The code pushes the buttons under it past the dialog's end.
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let down =
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-2000.)));
        window.scroll("pairing-code", down, cx);
    })
    .expect("window");
    click(cx, window, "pairing-copy");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert!(
        copied.is_some_and(|link| link.starts_with("http://127.0.0.1:1/#v=2&i=")),
        "the invitation's link is copied, never a pairing's"
    );
    click(cx, window, "pairing-show");
    assert!(!has(cx, window, "pairing-code"));
    assert!(!has(cx, window, "pairing-copy"));
    click(cx, window, "pairing-cancel");
    assert!(!has(cx, window, "pairing-show"), "nothing to show");
    assert!(!has(cx, window, "pairing-forget"), "nobody was paired");
    assert_eq!(labelled(cx, window, "Remote: no phone paired"), 1);
}
