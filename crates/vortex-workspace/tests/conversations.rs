//! The conversations page a chat opens from its name: searching the
//! stored conversations and switching to one. And, as the same windows with
//! a stand-in agent, what the phone writes to a session through the hub.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod conversations {
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AnyWindowHandle, AppContext as _, ElementId, TestAppContext};
    use vortex_remote::{FromPhone, ToPhone};

    use super::common::{Stored, chats, click, labels, no_accounts, open_in, pick, spawned};

    mod listed;
    mod two_windows;
    mod worktrees;

    fn open(cx: &mut TestAppContext, backend: Stored) -> AnyWindowHandle {
        open_in(
            cx,
            backend,
            None,
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        )
    }

    fn has(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(ElementId::Name(id.into())).is_some()
        })
        .expect("window")
    }

    fn last_resume(backend: &Stored) -> Option<String> {
        backend
            .0
            .borrow()
            .last()
            .and_then(|spec| spec.resume.clone())
    }

    #[gpui_kit::test]
    fn a_tab_not_in_front_is_gone_to_before_its_name_opens_anything(cx: &mut TestAppContext) {
        let window = open(cx, Stored::default());
        pick(cx, window, "s-new");
        click(cx, window, "chat-split-right");
        let other = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let tabs = window.find_all("chat-tab-title");
                let leftmost = tabs.iter().map(gpui_kit::test::ElementSnapshot::bounds);
                let leftmost = leftmost
                    .min_by(|a, b| f32::from(a.origin.x).total_cmp(&f32::from(b.origin.x)))
                    .expect("tabs");
                // Past the project, on the conversation's name.
                gpui_kit::point(leftmost.right() - gpui_kit::px(8.), leftmost.center().y)
            })
            .expect("window");
        let mut visual = gpui_kit::VisualTestContext::from_window(window, cx);
        visual.simulate_click(other, gpui_kit::Modifiers::default());
        visual.run_until_parked();
        assert!(!has(cx, window, "conversations-overlay"), "only gone to");
        let front = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.find("chat-title").bounds()
            })
            .expect("window");
        assert!(front.contains(&other), "the clicked tab is in front now");
        for part in ["chat-project", "chat-title"] {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.right_click(part, cx);
            })
            .expect("window");
            cx.run_until_parked();
            assert!(has(cx, window, "popup-menu"), "the tab's menu on {part}");
            cx.update_window(window, |_, window, cx| window.press("escape", cx))
                .expect("window");
            cx.run_until_parked();
        }
        click(cx, window, "chat-title");
        assert!(has(cx, window, "conversations-overlay"));

        // Gone to another tab and back, the page still has the keyboard.
        let away = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let tabs = window.find_all("chat-tab-title");
                let mut tabs = tabs.iter().map(|tab| tab.bounds().center());
                tabs.find(|tab| !front.contains(tab)).expect("tab")
            })
            .expect("window");
        let mut visual = gpui_kit::VisualTestContext::from_window(window, cx);
        for tab in [away, other] {
            visual.simulate_click(tab, gpui_kit::Modifiers::default());
            visual.run_until_parked();
        }
        assert!(has(cx, window, "conversations-overlay"));
        cx.update_window(window, |_, window, cx| window.press("escape", cx))
            .expect("window");
        cx.run_until_parked();
        assert!(!has(cx, window, "conversations-overlay"));
    }

    #[gpui_kit::test]
    fn the_chats_name_opens_its_conversations_and_switches_to_one(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open(cx, backend.clone());
        pick(cx, window, "s-new");
        click(cx, window, "chat-title");
        assert!(has(cx, window, "conversations-overlay"));
        assert!(has(cx, window, "conversation-s-old"));
        click(cx, window, "conversations-search");
        cx.update_window(window, |_, window, cx| window.input("release", cx))
            .expect("window");
        cx.run_until_parked();
        assert!(has(cx, window, "conversation-s-old"));
        assert!(
            !has(cx, window, "conversation-s-new"),
            "the search hides it"
        );
        let started = spawned(&backend);
        click(cx, window, "conversation-s-old");
        assert!(!has(cx, window, "conversations-overlay"));
        assert_eq!(spawned(&backend), started + 1);
        assert_eq!(last_resume(&backend).as_deref(), Some("s-old"));
        assert!(labels(cx, window, "Plan the release") > 0, "shown");
        assert_eq!(labels(cx, window, "Fix the build"), 0, "in its place");
        assert_eq!(chats(cx, window).len(), 1);
    }

    #[gpui_kit::test]
    fn a_picked_conversation_keeps_its_listed_name(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open(cx, backend);
        pick(cx, window, "s-new");
        pick(cx, window, "s-named");
        assert!(
            labels(cx, window, "Session: Ship v2") > 0,
            "named as listed, not after its first message"
        );
        assert_eq!(
            labels(cx, window, "Session: Start the work on the next version"),
            0,
            "not its first message"
        );
    }

    /// Renames the conversation of the only chat from its tab's menu.
    fn rename_from_the_tab(cx: &mut TestAppContext, window: AnyWindowHandle, name: &str) {
        let select_all = if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        };
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.right_click("chat-tab-title", cx);
        })
        .expect("window");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // New, two in a worktree, two splits, to a new window, —, three
            // that close, —, then rename.
            window.within("popup-menu").click(11_usize, cx);
        })
        .expect("window");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(select_all, cx);
            window.input(name, cx);
            window.press("enter", cx);
        })
        .expect("window");
        cx.run_until_parked();
    }

    /// Says `text` in the only chat, which the stand-in answers as a new
    /// conversation of the id after `id:`.
    fn say(cx: &mut TestAppContext, window: AnyWindowHandle, text: &str) {
        click(cx, window, "chat-composer");
        cx.update_window(window, |_, window, cx| {
            window.input(text, cx);
            window.press("enter", cx);
        })
        .expect("window");
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_name_the_user_gave_replaces_the_title_the_harness_made(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open(cx, backend);
        pick(cx, window, "s-new");
        assert!(labels(cx, window, "Session: Fix the build") > 0);
        rename_from_the_tab(cx, window, "Release notes");
        assert!(
            labels(cx, window, "Session: Release notes") > 0,
            "shown under the name given"
        );
        assert_eq!(labels(cx, window, "Session: Fix the build"), 0);
        // Another turn lists the conversations again, which keeps the name.
        say(cx, window, "id:s-new");
        assert!(
            labels(cx, window, "Session: Release notes") > 0,
            "still under it after the conversations were listed again"
        );
        click(cx, window, "chat-title");
        assert!(labels(cx, window, "Release notes") > 0, "listed by it too");
    }

    #[gpui_kit::test]
    fn a_new_conversation_not_listed_yet_takes_its_name(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open(cx, backend);
        say(cx, window, "id:s-fresh");
        rename_from_the_tab(cx, window, "Release notes");
        assert!(labels(cx, window, "Session: Release notes") > 0);
        say(cx, window, "id:s-fresh");
        assert!(
            labels(cx, window, "Session: Release notes") > 0,
            "the listing, which lacks it, does not take the name back"
        );
    }

    #[gpui_kit::test]
    fn a_name_is_kept_in_the_data_folder(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let window = open_in(
            cx,
            Stored::default(),
            Some(dir.path().join("layouts.json")),
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        pick(cx, window, "s-new");
        rename_from_the_tab(cx, window, "Release notes");
        let kept = std::fs::read_to_string(dir.path().join("session-names.json"));
        assert!(
            kept.is_ok_and(|text| text.contains("Release notes")),
            "written beside the layouts"
        );
    }

    #[gpui_kit::test]
    fn escape_or_the_shown_conversation_closes_the_page(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open(cx, backend.clone());
        pick(cx, window, "s-new");
        click(cx, window, "chat-title");
        cx.update_window(window, |_, window, cx| window.press("escape", cx))
            .expect("window");
        cx.run_until_parked();
        assert!(!has(cx, window, "conversations-overlay"));
        click(cx, window, "chat-title");
        let started = spawned(&backend);
        click(cx, window, "conversation-s-new");
        assert!(!has(cx, window, "conversations-overlay"));
        assert_eq!(spawned(&backend), started, "nothing opened again");
    }

    fn send(session: &str, text: &str) -> FromPhone {
        FromPhone::Send {
            session: session.to_owned(),
            text: text.to_owned(),
            attachments: Vec::new(),
            waits: false,
            receipt: String::new(),
        }
    }

    #[gpui_kit::test]
    fn a_message_from_the_phone_reaches_the_session_it_names(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open_in(
            cx,
            backend.clone(),
            None,
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
        let session = hub.read_with(cx, |hub, _| hub.session_ids()).remove(0);
        // The chat starts its agent when it opens.
        let started = spawned(&backend);

        hub.update(cx, |hub, cx| {
            hub.handle(send("no-such-session", "to nobody"), cx);
        });
        cx.run_until_parked();
        assert_eq!(
            labels(cx, window, "to nobody"),
            0,
            "a closed session takes nothing"
        );
        assert_eq!(spawned(&backend), started, "and starts nothing");

        hub.update(cx, |hub, cx| {
            hub.handle(send(&session, "from the phone"), cx);
        });
        cx.run_until_parked();
        assert_eq!(
            labels(cx, window, "from the phone"),
            1,
            "the named one gets it"
        );

        // Allowing what is not asked changes nothing, and does not fail.
        let answer = FromPhone::Answer {
            session,
            request: "not-asked".to_owned(),
            allow: true,
            lasting: false,
            note: String::new(),
        };
        hub.update(cx, |hub, cx| hub.handle(answer, cx));
        cx.run_until_parked();
        assert_eq!(labels(cx, window, "from the phone"), 1);
    }

    /// A phone keeps its message until Vortex says it came, and sends it again
    /// when that word was lost.
    #[gpui_kit::test]
    fn a_message_sent_twice_under_one_receipt_goes_on_once(cx: &mut TestAppContext) {
        let folder = Some(env!("CARGO_MANIFEST_DIR").into());
        let window = open_in(cx, Stored::default(), None, no_accounts(), folder);
        let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
        let told = hub.update(cx, |hub, _| hub.overhear());
        let session = hub.read_with(cx, |hub, _| hub.session_ids()).remove(0);
        for (session, receipt, taken) in [
            ("gone", "r0", false),
            (&session, "r1", true),
            (&session, "r1", true),
        ] {
            let message = FromPhone::Send {
                session: session.to_owned(),
                text: "from the phone".to_owned(),
                attachments: Vec::new(),
                waits: false,
                receipt: receipt.to_owned(),
            };
            hub.update(cx, |hub, cx| hub.handle(message, cx));
            cx.run_until_parked();
            let receipt = receipt.to_owned();
            let received = ToPhone::Received { receipt, taken };
            let mut heard = std::iter::from_fn(|| told.try_recv().ok());
            assert!(heard.any(|message| message == received), "{received:?}");
        }
        assert_eq!(labels(cx, window, "from the phone"), 1);
    }
}
