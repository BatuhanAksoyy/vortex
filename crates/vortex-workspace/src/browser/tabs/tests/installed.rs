//! With the browser installed on this machine; these pass without checking
//! anything where there is none.

use std::time::Duration;

use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use vortex_bridge::Browse;

use super::{BrowserTabs, tabs, text};
use crate::browser::{Browser, live::State};

/// Asks for something in the browser and waits until `done`.
fn until(cx: &mut TestAppContext, what: &str, done: impl Fn(&TestAppContext) -> bool) {
    for _ in 0..200 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("not {what}");
}

struct Running {
    window: AnyWindowHandle,
    tabs: Entity<BrowserTabs>,
    _profile: tempfile::TempDir,
}

impl Running {
    fn start(cx: &mut TestAppContext) -> Option<Self> {
        vortex_browser::find()?;
        cx.executor().allow_parking();
        let (window, tabs) = tabs(cx);
        let dir = tempfile::tempdir().unwrap();
        let profile = Some(dir.path().join("profile"));
        tabs.update(cx, |tabs, cx| {
            tabs.profile.clone_from(&profile);
            tabs.tabs[0]
                .browser
                .update(cx, |browser, _| browser.profile = profile);
        });
        let running = Self {
            window,
            tabs,
            _profile: dir,
        };
        let url = "about:blank".to_owned();
        running.ask(cx, Browse::Navigate { url });
        let first = running.browser(cx, 0);
        until(cx, "opened", |cx| is_open(cx, &first));
        Some(running)
    }

    fn browser(&self, cx: &TestAppContext, at: usize) -> Entity<Browser> {
        cx.read_entity(&self.tabs, |tabs, _| tabs.tabs[at].browser.clone())
    }

    /// As the agent; the answer comes later.
    fn ask(
        &self,
        cx: &mut TestAppContext,
        request: Browse,
    ) -> async_channel::Receiver<super::Reply> {
        let (reply, answer) = async_channel::unbounded();
        cx.update_window(self.window, |_, window, cx| {
            self.tabs
                .update(cx, |tabs, cx| tabs.serve(request, reply, window, cx));
        })
        .expect("window");
        answer
    }
}

fn is_open(cx: &TestAppContext, browser: &Entity<Browser>) -> bool {
    cx.read_entity(browser, |browser, _| {
        matches!(browser.state, State::Open(_))
    })
}

fn pass_minutes(cx: &mut TestAppContext, minutes: u64) {
    cx.executor().advance_clock(Duration::from_mins(minutes));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn an_unseen_page_closes_unless_something_was_typed_in_it(cx: &mut TestAppContext) {
    let Some(running) = Running::start(cx) else {
        return;
    };
    let browser = running.browser(cx, 0);
    browser.update(cx, |browser, _| browser.typing.typed = true);
    pass_minutes(cx, 11);
    assert!(is_open(cx, &browser), "what was typed would be gone");
    browser.update(cx, |browser, _| browser.typing.typed = false);
    pass_minutes(cx, 11);
    let away = cx.read_entity(&browser, |browser, _| {
        matches!(browser.state, State::PutAway)
    });
    assert!(away, "closed");
}

#[gpui_kit::test]
fn a_window_a_page_opens_is_a_tab_until_it_closes(cx: &mut TestAppContext) {
    let Some(running) = Running::start(cx) else {
        return;
    };
    let evaluate = |expression: &str| Browse::Evaluate {
        expression: expression.to_owned(),
    };
    let shown = |cx: &TestAppContext| {
        cx.read_entity(&running.tabs, |tabs, _| (tabs.tabs.len(), tabs.active))
    };
    running.ask(cx, evaluate("window.open('about:blank'), 1"));
    until(cx, "in a tab of its own", |cx| shown(cx) == (2, 1));

    let answer = running.ask(cx, evaluate("String(!!opener)"));
    until(cx, "answered", |_| !answer.is_empty());
    let answer = answer.try_recv().unwrap();
    assert!(text(&answer).starts_with("true"), "{}", text(&answer));

    running.ask(cx, evaluate("window.close()"));
    until(cx, "back at the page", |cx| shown(cx) == (1, 0));
    assert!(is_open(cx, &running.browser(cx, 0)));
}
