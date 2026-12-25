use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Image, ImageFormat, IntoElement,
    Render, RenderImage, TestAppContext, Window, WindowBounds, WindowOptions, img, px, size,
};
use vortex_bridge::{Browse, Content, Reply, TabAction, Tabs, View};

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use super::{BrowserEvent, BrowserTabs, KeptBrowser};
use crate::browser::live::State;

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

/// Draws a picture, so its window's textures hold it.
struct Drawn(Arc<RenderImage>);

impl Render for Drawn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        img(self.0.clone())
    }
}

#[gpui_kit::test]
fn a_closed_tab_leaves_no_picture_in_the_windows(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let picture = Image::from_bytes(ImageFormat::Pnm, b"P5 1 1 255\n\0".to_vec());
    let picture = cx.update(|cx| picture.to_image_data(cx.svg_renderer()).unwrap());
    let drawn = cx.open_window(size(px(9.), px(9.)), |_, _| Drawn(picture.clone()));
    cx.run_until_parked();
    let held = |cx: &mut TestAppContext| {
        let held = drawn.update(cx, |_, window, _| window.has_image_atlas_entry(&picture));
        held.unwrap()
    };
    tabs.update(cx, |tabs, cx| {
        let shown = Some((picture.clone(), 1.));
        tabs.tabs[0]
            .browser
            .update(cx, |browser, _| browser.picture = shown);
    });
    assert!(held(cx));
    ask(cx, window, &tabs, TabAction::Close, None);
    assert!(!held(cx));
}

/// Passes without checking anything where no browser is installed.
#[gpui_kit::test]
fn a_page_an_agent_opened_unseen_closes_when_unused(cx: &mut TestAppContext) {
    if vortex_browser::find().is_none() {
        return;
    }
    cx.executor().allow_parking();
    let (window, tabs) = tabs(cx);
    let dir = tempfile::tempdir().unwrap();
    let browser = cx.read_entity(&tabs, |tabs, _| tabs.tabs[0].browser.clone());
    let profile = Some(dir.path().join("profile"));
    browser.update(cx, |browser, _| browser.profile = profile);
    let (reply, _answer) = async_channel::unbounded();
    let url = "about:blank".to_owned();
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| {
            tabs.serve(Browse::Navigate { url }, reply, window, cx);
        });
    })
    .expect("window");
    let is = |cx: &TestAppContext, state: fn(&State) -> bool| {
        cx.read_entity(&browser, |browser, _| state(&browser.state))
    };
    for _ in 0..200 {
        cx.run_until_parked();
        if is(cx, |state| matches!(state, State::Open(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(is(cx, |state| matches!(state, State::Open(_))), "opened");
    cx.executor().advance_clock(Duration::from_mins(11));
    cx.run_until_parked();
    assert!(is(cx, |state| matches!(state, State::PutAway)), "closed");
}

#[gpui_kit::test]
fn tabs_come_back_and_only_the_one_in_front_opens(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    assert_eq!(cx.update(|cx| tabs.read(cx).to_keep(cx)), None);
    let kept = KeptBrowser {
        tabs: ["http://localhost:5173/", "http://localhost:6006/"]
            .map(str::to_owned)
            .into(),
        active: 1,
    };
    let come_back = kept.clone();
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| {
            tabs.restore(come_back, window, cx);
            tabs.set_shown(true, window, cx);
        });
    })
    .expect("window");
    assert_eq!(cx.update(|cx| tabs.read(cx).to_keep(cx)), Some(kept));
    let waits: Vec<bool> = cx.read_entity(&tabs, |tabs, cx| {
        let browsers = tabs.tabs.iter().map(|tab| tab.browser.read(cx));
        browsers
            .map(|browser| matches!(browser.state, State::PutAway))
            .collect()
    });
    assert_eq!(waits, [true, false], "the other waits to be seen");
}

#[gpui_kit::test]
fn the_agent_sets_the_size_of_the_next_page(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let (reply, answer) = async_channel::unbounded();
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| {
            tabs.serve(Browse::View(View::Phone), reply, window, cx);
        });
    })
    .expect("window");
    let said = answer.try_recv().expect("answered");
    assert_eq!(text(&said), "The page is laid out as Phone, 390 x 844 now.");
}
