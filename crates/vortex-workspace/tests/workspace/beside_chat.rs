//! What opens beside the chats, the browser and the terminal, and where the
//! layout settings put it.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

use super::super::project::*;
use super::bounds;

#[gpui_kit::test]
fn the_browser_opens_on_the_chats_right(cx: &mut TestAppContext) {
    // As by default, whatever the user's own settings say.
    let dir = laid_out(r#"{ "side_panel": "left", "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    click(cx, window, "toggle-browser");
    let lefts = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            ["side-panel", "chat", "browser"].map(|id| window.find(id).bounds().left())
        })
        .expect("window");
    assert!(lefts[0] < lefts[1] && lefts[1] < lefts[2], "{lefts:?}");
    assert!(has(cx, window, "browser-notice"));
    click(cx, window, "browser-phone");
    click(cx, window, "browser-close");
    assert!(!has(cx, window, "browser"));
    assert!(has(cx, window, "side-panel"));
}

#[gpui_kit::test]
fn ctrl_backtick_puts_the_terminal_in_the_browsers_place(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, "ctrl-`");
    assert!(has(cx, window, "terminal"));
    let [chat, terminal, _] = bounds(cx, window, ["chat", "terminal", "activity-bar"]);
    assert!(chat.right() <= terminal.left(), "{chat:?} {terminal:?}");
    click(cx, window, "toggle-browser");
    assert!(has(cx, window, "browser"), "one at a time");
    assert!(!has(cx, window, "terminal"));
    press(cx, window, "ctrl-`");
    assert!(has(cx, window, "terminal"));
    assert!(!has(cx, window, "browser"));
    press(cx, window, "ctrl-`");
    assert!(!has(cx, window, "terminal"), "from inside the terminal too");
    click(cx, window, "toggle-terminal");
    click(cx, window, "terminal-close");
    assert!(!has(cx, window, "terminal"));
    click(cx, window, "toggle-terminal");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal-close-tab", 1_u32), cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert!(!has(cx, window, "terminal"), "it closes with its last tab");
    click(cx, window, "toggle-terminal");
    assert!(has(cx, window, "terminal"), "on a new one");
}

/// A project whose own settings set `layout`.
fn laid_out(layout: &str) -> tempfile::TempDir {
    let dir = project();
    std::fs::create_dir_all(dir.path().join(".vortex")).expect("mkdir");
    let settings = format!("{{ \"layout\": {layout} }}");
    std::fs::write(dir.path().join(".vortex/settings.json"), settings).expect("write");
    dir
}

#[gpui_kit::test]
fn the_side_panel_and_browser_go_where_the_settings_put_them(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "side_panel": "right", "browser": "left" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    click(cx, window, "toggle-browser");
    let [browser, chat, side] = bounds(cx, window, ["browser", "chat", "side-panel"]);
    assert!(browser.left() < chat.left() && chat.left() < side.left());
    let [_, side, bar] = bounds(cx, window, ["chat", "side-panel", "activity-bar"]);
    assert!(side.left() < bar.left(), "the bar is on the window's edge");
    let [browser, _, side] = bounds(cx, window, ["toggle-browser", "chat", "toggle-side-panel"]);
    let middle = chat.center().x;
    assert!(
        browser.right() < middle && middle < side.left(),
        "each on its side"
    );
}

#[gpui_kit::test]
fn the_browser_can_sit_under_the_chats(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "bottom", "title_bar_buttons": false }"#);
    let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    assert!(!has(cx, window, "toggle-browser"), "hidden by the settings");
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.toggle_browser(window, cx));
    })
    .expect("window");
    let [chat, browser, _] = bounds(cx, window, ["chat", "browser", "activity-bar"]);
    assert!(chat.bottom() <= browser.top(), "{chat:?} {browser:?}");
}
