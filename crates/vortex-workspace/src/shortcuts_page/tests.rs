use std::path::PathBuf;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Bounds, Entity, TestAppContext, WindowBounds, WindowHandle, WindowOptions, px,
    size,
};

use super::ShortcutsPage;

const QUICK_OPEN: &str = "workbench.action.quickOpen";

/// The page alone in a window, over a file of its own, so the user's own
/// keybindings are never written.
fn page(cx: &mut TestAppContext, file: PathBuf) -> WindowHandle<ShortcutsPage> {
    cx.update(gpui_kit::init);
    cx.update(crate::config::init);
    let window = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                gpui_kit::Point::default(),
                size(px(1000.), px(800.)),
            ))),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            cx.new(|cx| ShortcutsPage::new(file, window, cx))
        })
        .expect("window")
    });
    cx.run_until_parked();
    window
}

fn click(cx: &mut TestAppContext, window: WindowHandle<ShortcutsPage>, id: &str) {
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(gpui_kit::SharedString::from(id.to_owned()), cx);
    })
    .expect("window");
    cx.run_until_parked();
}

fn keys(cx: &mut TestAppContext, page: &Entity<ShortcutsPage>) -> Vec<String> {
    page.read_with(cx, |page, cx| page.keys(QUICK_OPEN, cx))
}

fn search(cx: &mut TestAppContext, window: WindowHandle<ShortcutsPage>, text: &'static str) {
    let page = window.entity(cx).expect("page");
    let search = page.read_with(cx, |page, _| page.search.clone());
    cx.update_window(window.into(), |_, window, cx| {
        search.update(cx, |search, cx| search.set_value(text, window, cx));
    })
    .expect("window");
    cx.run_until_parked();
}

/// Presses each of `chords`, and waits long enough for one more.
fn press(cx: &mut TestAppContext, window: WindowHandle<ShortcutsPage>, chords: &[&str]) {
    cx.update_window(window.into(), |_, window, cx| {
        for chord in chords {
            window.press(chord, cx);
        }
    })
    .expect("window");
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
}

fn told(cx: &mut TestAppContext, window: WindowHandle<ShortcutsPage>, id: &'static str) -> String {
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let shown = window.try_find(id);
        shown.map_or_else(String::new, |it| it.label().unwrap_or_default().to_owned())
    })
    .expect("window")
}

#[gpui_kit::test]
fn pressed_keys_replace_a_commands_shortcut_until_it_is_reset(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("keybindings.json");
    let window = page(cx, file.clone());
    let page: Entity<ShortcutsPage> = window.entity(cx).expect("page");
    assert_eq!(keys(cx, &page).len(), 1, "the default");

    click(cx, window, &format!("shortcut-change-{QUICK_OPEN}"));
    press(cx, window, &["ctrl-alt-o"]);
    assert_eq!(keys(cx, &page), ["ctrl-alt-o"]);
    let written = std::fs::read_to_string(&file).expect("written");
    assert!(written.contains("ctrl+alt+o"), "{written}");

    click(cx, window, &format!("shortcut-reset-{QUICK_OPEN}"));
    assert_eq!(keys(cx, &page).len(), 1);
    assert_ne!(keys(cx, &page), ["ctrl-alt-o"], "the default again");

    click(cx, window, &format!("shortcut-remove-{QUICK_OPEN}"));
    assert_eq!(keys(cx, &page), [] as [&str; 0]);
}

#[gpui_kit::test]
fn the_search_finds_commands_by_name(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let window = page(cx, dir.path().join("keybindings.json"));
    let page: Entity<ShortcutsPage> = window.entity(cx).expect("page");
    search(cx, window, "split editor");
    let shown = page.read_with(cx, |page, cx| {
        let shown = page.shown(cx);
        let ids = shown
            .iter()
            .flat_map(|(_, listed)| listed.iter().map(|it| it.id));
        ids.collect::<Vec<_>>()
    });
    assert_eq!(shown, ["workbench.action.splitEditor"]);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("shortcut-workbench.action.splitEditor")
                .is_some()
        );
        assert!(
            window
                .try_find("shortcut-workbench.action.quickOpen")
                .is_none()
        );
    })
    .expect("window");

    search(cx, window, "nothing like it");
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let none = window.try_find("No shortcuts match “nothing like it”.");
        assert!(none.is_some());
    })
    .expect("window");
}

#[gpui_kit::test]
fn a_letter_alone_is_refused_and_a_second_press_waited_for(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let window = page(cx, dir.path().join("keybindings.json"));
    let page: Entity<ShortcutsPage> = window.entity(cx).expect("page");
    let change = format!("shortcut-change-{QUICK_OPEN}");
    click(cx, window, &change);
    press(cx, window, &["a"]);
    let why = told(cx, window, "shortcuts-error");
    assert!(why.starts_with("A alone is for typing"), "{why}");
    press(cx, window, &["shift-b"]);
    assert_eq!(keys(cx, &page).len(), 1, "still the default");
    press(cx, window, &["f7"]);
    assert_eq!(keys(cx, &page), ["f7"], "a function key can be alone");

    click(cx, window, &change);
    press(cx, window, &["ctrl-alt-k", "x"]);
    assert_eq!(keys(cx, &page), ["ctrl-alt-k x"]);
    assert_eq!(told(cx, window, "shortcuts-error"), "");
}

#[gpui_kit::test]
fn keys_in_use_are_taken_only_once_agreed_to(cx: &mut TestAppContext) {
    const SPLIT: &str = "workbench.action.splitEditor";
    const UNDO: &str = "undo";
    let dir = tempfile::tempdir().expect("tempdir");
    let window = page(cx, dir.path().join("keybindings.json"));
    let page: Entity<ShortcutsPage> = window.entity(cx).expect("page");
    let of = |cx: &mut TestAppContext, id: &str| page.read_with(cx, |page, cx| page.keys(id, cx));
    let used = of(cx, SPLIT);
    let change = format!("shortcut-change-{QUICK_OPEN}");
    click(cx, window, &change);
    press(cx, window, &[&used[0]]);
    let asked = told(cx, window, "shortcut-asked");
    assert!(asked.contains("is used by Split Editor"), "{asked}");
    click(cx, window, "shortcut-keep");
    assert_ne!(keys(cx, &page), used);
    assert_eq!(of(cx, SPLIT), used);

    click(cx, window, &change);
    press(cx, window, &[&used[0]]);
    click(cx, window, "shortcut-replace");
    assert_eq!(keys(cx, &page), used);
    assert_eq!(of(cx, SPLIT), [] as [&str; 0]);

    let undo = of(cx, UNDO);
    assert_eq!(undo.len(), 1, "the text boxes' own");
    click(cx, window, &change);
    press(cx, window, &[&undo[0]]);
    assert!(told(cx, window, "shortcut-asked").ends_with("is used by Undo."));
    click(cx, window, "shortcut-replace");
    assert_eq!(of(cx, UNDO), [] as [&str; 0]);
    search(cx, window, "undo");
    click(cx, window, "shortcut-reset-undo");
    assert_eq!(of(cx, UNDO), undo);
}
