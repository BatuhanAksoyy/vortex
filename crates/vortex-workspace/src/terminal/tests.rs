//! Tabs and the agent's calls, without a shell: tests run none.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, TestAppContext, WindowBounds, WindowOptions,
    px, size,
};
use vortex_bridge::{Content, Reply, TerminalCall};

use super::{Before, Home, KeptTerminals, TerminalPanel, TerminalTabs, keeping::KeptTerminal};

fn tabs(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<TerminalTabs>) {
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
            cx.new(|cx| {
                let mut tabs = TerminalTabs::new(Home::default());
                tabs.open(None, window, cx);
                tabs
            })
        });
        window.expect("window")
    });
    cx.run_until_parked();
    (window, tabs)
}

/// What the agent hears back from `call`.
fn ask(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    tabs: &Entity<TerminalTabs>,
    call: TerminalCall,
) -> Reply {
    let (reply, answer) = async_channel::unbounded();
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| tabs.serve(call, &reply, window, cx));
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

fn has(cx: &mut TestAppContext, window: AnyWindowHandle, id: (&'static str, u32)) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
    .expect("window")
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: impl Into<gpui_kit::ElementId>) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .expect("window");
    cx.run_until_parked();
}

#[gpui_kit::test]
fn tabs_open_and_close(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    click(cx, window, "terminal-new");
    assert!(has(cx, window, ("terminal-close-tab", 2)));
    click(cx, window, ("terminal-close-tab", 1_u32));
    assert!(!has(cx, window, ("terminal-close-tab", 1)));
    click(cx, window, "terminal-new");
    assert!(
        has(cx, window, ("terminal-close-tab", 3)),
        "numbers are not reused"
    );
    let count = cx.update(|cx| tabs.read(cx).tabs().len());
    assert_eq!(count, 2);
    click(cx, window, ("terminal-close-tab", 2_u32));
    click(cx, window, ("terminal-close-tab", 3_u32));
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| tabs.wake(window, cx));
    })
    .expect("window");
    assert!(
        has(cx, window, ("terminal-close-tab", 1)),
        "with every tab closed, counting starts again"
    );
}

#[gpui_kit::test]
fn the_agent_runs_in_a_tab_of_its_own(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    tabs.update(cx, |tabs, _| tabs.set_agent("Codex"));
    let unseen = |cx: &mut TestAppContext| cx.update(|cx| tabs.read(cx).is_unseen());
    let _ = ask(cx, window, &tabs, TerminalCall::List);
    assert!(!unseen(cx), "looking changes nothing");
    let run = TerminalCall::Run {
        command: "bun dev".into(),
        terminal: None,
        wait: 0,
    };
    let reply = ask(cx, window, &tabs, run);
    assert!(reply.error, "no shell runs in tests");
    assert_eq!(text(&reply), "No shell runs here.");
    assert!(unseen(cx), "the title bar's button shows it");
    tabs.update(cx, |tabs, _| tabs.seen());
    assert!(!unseen(cx));
    let list = ask(cx, window, &tabs, TerminalCall::List);
    assert_eq!(
        text(&list),
        "1. Terminal (opened by the user, no shell)\n2. Terminal (opened by Codex, no shell)"
    );
    let read = ask(
        cx,
        window,
        &tabs,
        TerminalCall::Read {
            terminal: 1,
            lines: 5,
        },
    );
    assert_eq!(text(&read), "No shell runs here.", "the user's are read");
}

#[gpui_kit::test]
fn the_agent_types_only_in_its_own_tabs(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let send = |terminal| TerminalCall::Send {
        terminal,
        text: None,
        keys: vec!["ctrl+c".into()],
    };
    let refused = ask(cx, window, &tabs, send(1));
    assert!(refused.error);
    assert!(text(&refused).contains("the user's"), "{}", text(&refused));
    let missing = ask(cx, window, &tabs, TerminalCall::Close { terminal: 9 });
    assert!(
        text(&missing).contains("no terminal 9"),
        "{}",
        text(&missing)
    );
    cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| tabs.open(Some("Codex"), window, cx));
    })
    .expect("window");
    let closed = ask(cx, window, &tabs, TerminalCall::Close { terminal: 2 });
    assert_eq!(text(&closed), "Closed terminal 2.");
    assert!(!has(cx, window, ("terminal-close-tab", 2)));
}

#[gpui_kit::test]
fn a_terminal_running_nothing_closes_without_a_question(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    cx.update_window(window, |_, window, cx| {
        let panel = tabs.read(cx).tabs()[0].clone();
        tabs.update(cx, |tabs, cx| tabs.close(&panel, window, cx));
    })
    .expect("window");
    cx.run_until_parked();
    assert_eq!(cx.read_entity(&tabs, |tabs, _| tabs.count()), 0);
}

/// The number of the active tab, and those of the tabs in view.
fn split_shown(cx: &mut TestAppContext, tabs: &Entity<TerminalTabs>) -> (u32, Vec<u32>) {
    cx.update(|cx| {
        let tabs = tabs.read(cx);
        let number = |tab: &Entity<TerminalPanel>| tab.read(cx).number();
        let shown = tabs.shown.iter().map(number).collect();
        (number(&tabs.tabs[tabs.active]), shown)
    })
}

type Act = fn(&mut TerminalTabs, &mut gpui_kit::Window, &mut gpui_kit::Context<TerminalTabs>);

#[gpui_kit::test]
fn a_split_shows_every_shell_until_there_is_no_room(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let act = |cx: &mut TestAppContext, act: Act| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            tabs.update(cx, |tabs, cx| act(tabs, window, cx));
        })
        .expect("window");
        cx.run_until_parked();
    };
    act(cx, TerminalTabs::split);
    assert_eq!(
        split_shown(cx, &tabs),
        (2, vec![1, 2]),
        "the new one is in use"
    );
    act(cx, |tabs, window, cx| tabs.activate(0, window, cx));
    assert_eq!(
        split_shown(cx, &tabs),
        (1, vec![1, 2]),
        "each stays in place"
    );
    act(cx, TerminalTabs::split);
    assert_eq!(
        split_shown(cx, &tabs),
        (3, vec![1, 3, 2]),
        "beside the one in use"
    );
    act(cx, TerminalTabs::new_tab);
    assert_eq!(
        split_shown(cx, &tabs),
        (4, vec![1, 4, 2]),
        "a new tab takes the place of the one in use"
    );
    act(cx, |tabs, window, cx| tabs.activate(2, window, cx));
    assert_eq!(
        split_shown(cx, &tabs),
        (3, vec![1, 3, 2]),
        "as does a hidden one"
    );
    act(cx, TerminalTabs::split);
    act(cx, TerminalTabs::split);
    let (_, shown) = split_shown(cx, &tabs);
    assert_eq!(shown.len(), 5, "800 px hold five");
    act(cx, TerminalTabs::split);
    assert_eq!(split_shown(cx, &tabs).1, shown);
    act(cx, |tabs, window, cx| {
        let active = tabs.tabs[tabs.active].clone();
        tabs.remove(&active, window, cx);
    });
    assert_eq!(split_shown(cx, &tabs).1.len(), 4, "its place closes");
}

#[gpui_kit::test]
fn a_tab_opened_past_the_edge_is_brought_into_view(cx: &mut TestAppContext) {
    let (window, _) = tabs(cx);
    for _ in 0..11 {
        click(cx, window, "terminal-new");
    }
    let tab = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find(("terminal-tab-menu", 12_u32)).bounds()
    });
    let tab = tab.expect("window");
    assert!(tab.left() >= px(0.) && tab.right() < px(800.), "{tab:?}");
}

#[gpui_kit::test]
fn terminals_come_back_with_what_they_showed_and_start_nothing(cx: &mut TestAppContext) {
    let (window, tabs) = tabs(cx);
    let before = Before {
        text: "listening on 5173".into(),
        at: 0,
        command: Some("npm run dev".into()),
    };
    let kept = KeptTerminals {
        tabs: vec![
            KeptTerminal {
                number: 2,
                name: Some("server".into()),
                before: Some(before),
                ..KeptTerminal::default()
            },
            KeptTerminal {
                number: 5,
                ..KeptTerminal::default()
            },
        ],
        shown: vec![0, 1],
        active: 1,
    };
    let restored = cx.update_window(window, |_, window, cx| {
        tabs.update(cx, |tabs, cx| {
            let panel = tabs.tabs[0].clone();
            tabs.remove(&panel, window, cx);
            tabs.restore(kept.clone(), window, cx);
            tabs.to_keep(cx)
        })
    });
    assert_eq!(restored.expect("window"), Some(kept));
    assert_eq!(split_shown(cx, &tabs), (5, vec![2, 5]));
    let labels = cx.update(|cx| {
        let tabs = tabs.read(cx);
        tabs.tabs
            .iter()
            .map(|tab| tab.read(cx).label().to_string())
            .collect::<Vec<_>>()
    });
    assert_eq!(labels, ["server", "Terminal"]);
    click(cx, window, "terminal-run-again");
    let gone = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find("terminal-run-again").is_none()
    });
    assert!(gone.expect("window"));
}

#[cfg(unix)]
#[test]
fn the_shell_reports_the_login_exit_status() {
    for (command, result) in [("true", super::SUCCESS), ("false", super::FAILURE)] {
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", &super::tracked_command(command)])
            .output()
            .unwrap();
        assert_eq!(output.stdout, format!("\x1b]2;{result}\x07").as_bytes());
    }
}
