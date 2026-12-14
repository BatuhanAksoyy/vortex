use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, TestAppContext, WindowBounds, WindowOptions,
    px, size,
};
use vortex_bridge::{Browse, Content, Reply, TabAction, Tabs};

use std::{cell::Cell, rc::Rc};

use super::{BrowserEvent, BrowserTabs};

/// Tabs without a browser behind them: tests run none.
fn tabs(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<BrowserTabs>) {
    cx.update(gpui_kit::init);
    let (window, tabs) = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                gpui_kit::Point::default(),
                size(px(800.), px(600.)),
            ))),
            ..Default::default()
        };
        let window = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| BrowserTabs::new(None, window, cx))
        });
        window.expect("window")
    });
    cx.run_until_parked();
    (window, tabs)
}

fn ask(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    tabs: &Entity<BrowserTabs>,
    action: TabAction,
    tab: Option<u32>,
) -> Reply {
    let (reply, answer) = async_channel::unbounded();
    let call = Browse::Tabs(Tabs {
        action,
        tab,
        url: None,
    });
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| tabs.serve(call, reply, window, cx));
    })
    .expect("window");
    cx.run_until_parked();
    answer.try_recv().expect("answered")
}

fn text(reply: &Reply) -> &str {
    match reply.content.first() {
        Some(Content::Text(text)) => text,
        _ => "",
    }
}

#[gpui_kit::test]
fn the_agent_opens_lists_selects_and_closes_tabs(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    assert_eq!(cx.read_entity(&tabs, |tabs, _| tabs.tabs.len()), 1);
    let opened = ask(cx, window, &tabs, TabAction::Open, None);
    assert!(
        text(&opened).contains("2: New Tab (open, yours)"),
        "{}",
        text(&opened)
    );
    let selected = ask(cx, window, &tabs, TabAction::Select, Some(1));
    assert!(text(&selected).contains("1: New Tab (open, yours)"));
    let closed = ask(cx, window, &tabs, TabAction::Close, Some(1));
    assert!(!text(&closed).contains("1:"), "{}", text(&closed));
    assert!(text(&closed).contains("2: New Tab (open, yours)"));
    let missing = ask(cx, window, &tabs, TabAction::Select, Some(9));
    assert!(missing.error);
}

#[gpui_kit::test]
fn closing_the_last_tab_leaves_an_empty_one(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let closed = ask(cx, window, &tabs, TabAction::Close, None);
    assert!(
        text(&closed).contains("2: New Tab (open, yours)"),
        "{}",
        text(&closed)
    );
    assert_eq!(cx.read_entity(&tabs, |tabs, _| tabs.tabs.len()), 1);
}

#[gpui_kit::test]
fn the_close_button_of_the_last_tab_closes_the_panel(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let closed = Rc::new(Cell::new(false));
    let seen = closed.clone();
    let _subscription = cx.update(|cx| {
        cx.subscribe(&tabs, move |_, event: &BrowserEvent, _| {
            seen.set(matches!(event, BrowserEvent::Close));
        })
    });
    let number = cx.read_entity(&tabs, |tabs, _| tabs.tabs[0].number);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("browser-close-tab", number), cx);
    })
    .expect("window");
    assert!(closed.get());
    assert_eq!(cx.read_entity(&tabs, |tabs, _| tabs.tabs.len()), 1);
}

#[gpui_kit::test]
fn the_new_tab_button_opens_a_tab(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("browser-new-tab", cx);
        window.render_frame(cx);
    })
    .expect("window");
    assert_eq!(cx.read_entity(&tabs, |tabs, _| tabs.tabs.len()), 2);
}

#[gpui_kit::test]
fn the_agents_calls_stay_on_its_tab_when_the_user_looks_elsewhere(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    ask(cx, window, &tabs, TabAction::Open, None);
    // The user clicks the first tab while the agent works in the second.
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| tabs.select(0, window, cx));
    })
    .expect("window");
    let listed = ask(cx, window, &tabs, TabAction::List, None);
    assert!(
        text(&listed).contains("1: New Tab (open)\n"),
        "{}",
        text(&listed)
    );
    assert!(
        text(&listed).contains("2: New Tab (yours)"),
        "{}",
        text(&listed)
    );
}

#[gpui_kit::test]
fn the_agent_opening_a_tab_leaves_the_keyboard_where_it_is(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let typing = cx.update_window(window, |_, window, cx| {
        let typing = cx.focus_handle();
        typing.focus(window, cx);
        typing
    });
    let typing = typing.expect("window");
    ask(cx, window, &tabs, TabAction::Open, None);
    ask(cx, window, &tabs, TabAction::Select, Some(1));
    let kept = cx.update_window(window, |_, window, _| typing.is_focused(window));
    assert!(kept.expect("window"), "the agent did not take the keyboard");
}
