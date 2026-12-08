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
fn ctrl_backtick_puts_the_terminal_where_the_settings_put_it(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right", "terminal": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, "ctrl-`");
    assert!(has(cx, window, "terminal"));
    let [chat, terminal, _] = bounds(cx, window, ["chat", "terminal", "activity-bar"]);
    assert!(chat.right() <= terminal.left(), "{chat:?} {terminal:?}");
    click(cx, window, "toggle-browser");
    assert!(has(cx, window, "browser"), "both are open");
    assert!(has(cx, window, "terminal"));
    press(cx, window, "ctrl-`");
    assert!(!has(cx, window, "terminal"), "from inside the terminal too");
    assert!(has(cx, window, "browser"), "the browser stays");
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

#[gpui_kit::test]
fn the_terminal_opens_under_the_chats_by_default(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    assert!(!has(cx, window, "chat-terminal-mark"));
    press(cx, window, "ctrl-`");
    assert!(has(cx, window, "chat-terminal-mark"), "its tab says so");
    let [chat, terminal, _] = bounds(cx, window, ["chat", "terminal", "activity-bar"]);
    assert!(chat.bottom() <= terminal.top(), "{chat:?} {terminal:?}");
    click(cx, window, "toggle-browser");
    let [chat, browser, _] = bounds(cx, window, ["chat", "browser", "activity-bar"]);
    assert!(
        chat.right() <= browser.left(),
        "the browser keeps its own place"
    );
    let [terminal, browser, _] = bounds(cx, window, ["terminal", "browser", "activity-bar"]);
    assert!(
        terminal.right() <= browser.left(),
        "the terminal is under the chats only"
    );
    assert!(has(cx, window, "terminal"), "and stays open");
}

#[gpui_kit::test]
fn two_panels_in_one_place_share_it_and_close_alone(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right", "terminal": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "toggle-browser");
    click(cx, window, "toggle-terminal");
    let [chat, browser, terminal] = bounds(cx, window, ["chat", "browser", "terminal"]);
    assert!(chat.right() <= browser.left() && chat.right() <= terminal.left());
    let (high, low) = if browser.top() < terminal.top() {
        (browser, terminal)
    } else {
        (terminal, browser)
    };
    assert!(
        high.bottom() <= low.top() + gpui_kit::px(1.),
        "stacked: {high:?} {low:?}"
    );
    click(cx, window, "toggle-terminal");
    assert!(has(cx, window, "browser"), "closing one leaves the other");
    assert!(!has(cx, window, "terminal"));
}

#[gpui_kit::test]
fn two_panels_under_the_chats_sit_side_by_side(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "bottom", "terminal": "bottom" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "toggle-browser");
    click(cx, window, "toggle-terminal");
    let [chat, browser, terminal] = bounds(cx, window, ["chat", "browser", "terminal"]);
    assert!(chat.bottom() <= browser.top() && chat.bottom() <= terminal.top());
    let (left, right) = if browser.left() < terminal.left() {
        (browser, terminal)
    } else {
        (terminal, browser)
    };
    assert!(
        left.right() <= right.left() + gpui_kit::px(1.),
        "{left:?} {right:?}"
    );
}

#[gpui_kit::test]
fn panels_on_both_sides_leave_the_chats_their_room(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "side_panel": "left", "browser": "left", "terminal": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "activity-files");
    click(cx, window, "toggle-browser");
    click(cx, window, "toggle-terminal");
    let [chat, browser, terminal] = bounds(cx, window, ["chat", "browser", "terminal"]);
    assert!(browser.right() <= chat.left() && chat.right() <= terminal.left());
    assert!(chat.size.width >= gpui_kit::px(280.), "{chat:?}");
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

#[gpui_kit::test]
fn a_terminal_tab_has_a_menu_that_closes_the_others(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "title_bar_buttons": true }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, "ctrl-`");
    click(cx, window, "terminal-new");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let [first, second] = [1_u32, 2].map(|n| window.find(("terminal-tab-menu", n)).bounds());
        assert!(
            (100.0..=160.0).contains(&first.size.width.as_f32())
                && first.right().as_f32() <= second.left().as_f32() + 1.,
            "each cover is its own tab: {first:?} {second:?}"
        );
        window.right_click(("terminal-tab-menu", 1_u32), cx);
    })
    .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("popup-menu").is_some());
        // New Terminal, a separator, Close, Close Others.
        window.within("popup-menu").click(3usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("terminal-close-tab", 1_u32)).is_some());
        assert!(window.try_find(("terminal-close-tab", 2_u32)).is_none());
    })
    .expect("window");
    assert!(has(cx, window, "terminal"), "the panel stays open");
}

#[gpui_kit::test]
fn a_chat_tab_has_a_menu_that_opens_a_session(cx: &mut TestAppContext) {
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find_all("chat-tab-title").len(), 1);
        window.right_click("chat-tab-title", cx);
    })
    .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("popup-menu").is_some());
        window.within("popup-menu").click(0usize, cx);
    })
    .expect("window");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find_all("chat-tab-title").len(), 2);
    })
    .expect("window");
}

#[gpui_kit::test]
fn the_panel_toggle_key_of_vs_code_opens_and_closes_the_terminal(cx: &mut TestAppContext) {
    // VS Code's Toggle Panel: Cmd+J on a Mac, Ctrl+J elsewhere.
    let key = if cfg!(target_os = "macos") {
        "cmd-j"
    } else {
        "ctrl-j"
    };
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    press(cx, window, key);
    assert!(has(cx, window, "terminal"), "from the chat");
    press(cx, window, key);
    assert!(!has(cx, window, "terminal"), "from inside the terminal");
}

#[gpui_kit::test]
fn each_toggle_is_near_where_its_panel_opens(cx: &mut TestAppContext) {
    // The terminal under the chats, the browser on the right.
    let dir = laid_out(r#"{ "browser": "right", "terminal": "bottom" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    let [chat, terminal, browser] =
        bounds(cx, window, ["chat", "toggle-terminal", "toggle-browser"]);
    assert!(
        terminal.top() >= chat.bottom(),
        "under the chats: {terminal:?}"
    );
    assert!(
        browser.bottom() <= chat.top(),
        "the browser's in the title bar"
    );
    assert!(browser.left() > chat.center().x, "on the right");
}

#[gpui_kit::test]
fn a_terminal_on_the_left_has_its_button_on_the_left(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "browser": "right", "terminal": "left" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    let [chat, terminal, browser] =
        bounds(cx, window, ["chat", "toggle-terminal", "toggle-browser"]);
    assert!(terminal.right() < chat.center().x, "on the left");
    assert!(
        browser.left() > chat.center().x,
        "and the browser's on the right"
    );
}

#[gpui_kit::test]
fn without_a_status_bar_the_bottom_toggle_stays_in_the_title_bar(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "terminal": "bottom", "status_bar": false }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    let [chat, terminal, _] = bounds(cx, window, ["chat", "toggle-terminal", "activity-bar"]);
    assert!(terminal.bottom() <= chat.top(), "{terminal:?} {chat:?}");
}

/// Each of `id`'s elements, left to right.
fn all_left_to_right(
    cx: &mut TestAppContext,
    window: gpui_kit::AnyWindowHandle,
    id: &'static str,
) -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    let mut found = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let found = window.find_all(id);
            found
                .iter()
                .map(gpui_kit::test::ElementSnapshot::bounds)
                .collect::<Vec<_>>()
        })
        .expect("window");
    found.sort_by(|a, b| f32::from(a.left()).total_cmp(&f32::from(b.left())));
    found
}

#[gpui_kit::test]
fn split_chats_each_have_their_own_terminal_under_them(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "terminal": "bottom" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "chat-split-right");
    press(cx, window, "ctrl-`");
    let chats = all_left_to_right(cx, window, "chat");
    let terminals = all_left_to_right(cx, window, "terminal");
    assert_eq!(terminals.len(), 2, "one under each chat");
    for (chat, terminal) in chats.iter().zip(&terminals) {
        assert!(terminal.top() >= chat.bottom(), "{chat:?} {terminal:?}");
        assert!(
            terminal.left() >= chat.left() - gpui_kit::px(1.)
                && terminal.right() <= chat.right() + gpui_kit::px(1.),
            "{chat:?} {terminal:?}"
        );
    }

    // The right chat's close button takes only its terminal.
    let closes = all_left_to_right(cx, window, "terminal-close");
    let at = closes[1].center();
    cx.update_window(window, |_, window, cx| window.drag(at, at, cx))
        .expect("window");
    cx.run_until_parked();
    let terminals = all_left_to_right(cx, window, "terminal");
    assert_eq!(terminals.len(), 1, "the left one stays");
    assert!(terminals[0].left() < chats[1].left());

    // Toggled in the right chat, its terminal comes back.
    press(cx, window, "ctrl-`");
    assert_eq!(all_left_to_right(cx, window, "terminal").len(), 2);
}

#[gpui_kit::test]
fn a_terminal_placed_beside_the_chats_stays_one_for_the_active_chat(cx: &mut TestAppContext) {
    let dir = laid_out(r#"{ "terminal": "right" }"#);
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    click(cx, window, "chat-split-right");
    press(cx, window, "ctrl-`");
    assert_eq!(all_left_to_right(cx, window, "terminal").len(), 1);
}
