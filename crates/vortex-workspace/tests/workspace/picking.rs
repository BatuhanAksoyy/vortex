//! Quick open and the command palette, over each other and over a project
//! that changes meanwhile.

use std::time::Duration;

use gpui_kit::TestAppContext;

use super::super::project::*;

#[gpui_kit::test]
fn one_picker_takes_the_place_of_the_other(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, &primary("p"));
    press(cx, window, &primary("shift-p"));
    assert!(has(cx, window, "command-palette"));
    assert!(!has(cx, window, "quick-open"));
    press(cx, window, &primary("p"));
    assert!(has(cx, window, "quick-open"));
    press(cx, window, "escape");
    assert!(!has(cx, window, "quick-open"));
    assert!(
        !has(cx, window, "command-palette"),
        "nothing is left under it"
    );
}

#[gpui_kit::test]
fn the_settings_take_the_place_of_a_picker(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, &primary("shift-p"));
    press(cx, window, &primary(","));
    assert!(has(cx, window, "settings-page"));
    assert!(!has(cx, window, "command-palette"));
    press(cx, window, "escape");
    assert!(!has(cx, window, "settings-page"), "the keyboard is theirs");
}

#[gpui_kit::test]
fn a_picker_closes_when_another_command_runs(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    for (opens, picker) in [("shift-p", "command-palette"), ("p", "quick-open")] {
        press(cx, window, &primary(opens));
        assert!(has(cx, window, picker));
        press(cx, window, &primary("n"));
        assert!(!has(cx, window, picker), "{picker} covers the new session");
    }
}

#[gpui_kit::test]
async fn quick_open_finds_a_file_made_since_the_last_look(cx: &mut TestAppContext) {
    let dir = project();
    let root = vortex_sys::canonical(dir.path()).expect("canonical root");
    let (window, workspace) = open_workspace(cx, root.clone());
    let window = window.into();
    std::fs::write(root.join("agent_made.rs"), "").expect("write");
    press(cx, window, &primary("p"));
    type_text(cx, window, "agent_made");
    cx.executor().timer(Duration::from_secs(1)).await;
    cx.run_until_parked();
    press(cx, window, "enter");
    let active = cx.update(|cx| workspace.read(cx).active_file(cx));
    assert_eq!(active, Some(root.join("agent_made.rs")));
}
