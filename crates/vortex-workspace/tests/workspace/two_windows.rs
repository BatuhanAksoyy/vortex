//! Windows on projects with settings of their own.

use gpui_kit::{AppContext as _, TestAppContext, WindowOptions};
use vortex_workspace::Workspace;

use super::beside_chat::laid_out;
use crate::project::*;

fn open_second(cx: &mut TestAppContext, root: std::path::PathBuf) -> gpui_kit::AnyWindowHandle {
    let window = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let backend = std::rc::Rc::new(NoAgent);
            let accounts = no_accounts(cx);
            cx.new(|cx| Workspace::new(Some(root), backend, accounts, window, cx))
        })
        .expect("open second window")
        .0
    });
    cx.run_until_parked();
    window
}

fn bring_forward(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle) {
    cx.update_window(window, |_, window, _| window.activate_window())
        .expect("window");
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_front_window_goes_by_its_own_projects_settings(cx: &mut TestAppContext) {
    let hiding = laid_out(r#"{ "title_bar_buttons": false }"#);
    let plain = project();
    let (first, _) = open_workspace(cx, hiding.path().to_path_buf());
    let first = first.into();
    bring_forward(cx, first);
    assert!(!has(cx, first, "toggle-browser"));

    let second = open_second(cx, plain.path().to_path_buf());
    bring_forward(cx, second);
    assert!(has(cx, second, "toggle-browser"));
    cx.update_window(first, |_, window, _| window.refresh())
        .expect("window");
    assert!(
        !has(cx, first, "toggle-browser"),
        "behind, it keeps its own"
    );

    bring_forward(cx, first);
    assert!(
        !has(cx, first, "toggle-browser"),
        "the other window's settings stayed"
    );
}
