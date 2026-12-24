//! Choosing the folder a session works in, and the side panel following the
//! active session.

#[cfg(test)]
mod common;

#[cfg(test)]
mod projects {
    use std::path::{Path, PathBuf};

    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext};
    use vortex_chat::Brand;

    use super::common::{
        Stored, chats, click, labels, no_accounts, open_in, open_with, pick, spawned,
    };

    /// Two project folders, `one` and `two`, and their parent.
    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = vortex_sys::canonical(dir.path()).expect("canonical");
        let [one, two] = ["one", "two"].map(|name| root.join(name));
        for folder in [&one, &two] {
            std::fs::create_dir(folder).expect("mkdir");
            std::fs::write(folder.join("readme.md"), "# demo\n").expect("write");
        }
        (dir, one, two)
    }

    fn has(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
        .expect("window")
    }

    /// Opens `folder` from the projects page of the chat shown.
    fn choose(cx: &mut TestAppContext, window: AnyWindowHandle, folder: &Path) {
        click(cx, window, "chat-project");
        browse(cx, window, folder);
    }

    /// Chooses `folder` in the system's dialog.
    fn browse(cx: &mut TestAppContext, window: AnyWindowHandle, folder: &Path) {
        click(cx, window, "projects-browse");
        let chosen = folder.to_path_buf();
        cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
        cx.run_until_parked();
    }

    fn click_tab(cx: &mut TestAppContext, window: AnyWindowHandle, tab: usize) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.within("tab-bar").click(tab, cx);
        })
        .expect("window");
        cx.run_until_parked();
    }

    fn close_tab(cx: &mut TestAppContext, window: AnyWindowHandle, tab: usize) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.within("tab-bar").click(("close-tab", tab), cx);
        })
        .expect("window");
        cx.run_until_parked();
    }

    fn folder_of_last(backend: &Stored) -> Option<PathBuf> {
        let specs = backend.0.borrow();
        specs.last().map(|spec| spec.cwd.clone())
    }

    #[gpui_kit::test]
    fn a_chat_starts_without_a_folder_in_vortexs_own(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("temp dir");
        let own = vortex_sys::canonical(dir.path())
            .expect("canonical")
            .join("Vortex");
        let backend = Stored::default();
        let default = own.clone();
        let window = open_with(cx, backend.clone(), no_accounts(), None, move |workspace| {
            workspace.chatting_by_default_in(default)
        });
        assert!(has(cx, window, "start-page"));
        click(cx, window, "projects-default");
        assert!(own.is_dir(), "made when first used");
        assert!(!has(cx, window, "start-page"));
        assert_eq!(folder_of_last(&backend), Some(own.clone()));
        // Not offered again from a chat already there.
        click(cx, window, "chat-project");
        assert!(has(cx, window, "projects"));
        assert!(!has(cx, window, "projects-default"));
    }

    #[gpui_kit::test]
    fn without_a_folder_vortex_asks_for_one(cx: &mut TestAppContext) {
        let (_dir, one, _) = folders();
        let backend = Stored::default();
        let window = open_in(cx, backend.clone(), None, no_accounts(), None);
        assert!(has(cx, window, "start-page"));
        assert!(!has(cx, window, "activity-bar"), "nothing to show there");
        assert!(
            has(cx, window, "start-settings"),
            "settings need no project"
        );
        assert!(has(cx, window, "start-agent-claude"), "which CLIs run");
        assert!(has(cx, window, "start-agent-codex"));
        assert_eq!(spawned(&backend), 0);
        let brand = |cx: &mut TestAppContext| cx.read(|cx| cx.try_global().copied());
        assert_eq!(brand(cx), Some(Brand::Vortex), "no harness's yet");
        browse(cx, window, &one);
        assert!(!has(cx, window, "start-page"));
        assert_eq!(brand(cx), Some(Brand::Claude));
        assert_eq!(chats(cx, window).len(), 1);
        assert_eq!(folder_of_last(&backend), Some(one));
    }

    #[gpui_kit::test]
    fn a_blank_session_moves_and_a_used_one_opens_a_tab(cx: &mut TestAppContext) {
        let (_dir, one, two) = folders();
        let backend = Stored::default();
        let window = open_in(cx, backend.clone(), None, no_accounts(), Some(one.clone()));
        choose(cx, window, &two);
        assert_eq!(folder_of_last(&backend), Some(two));

        pick(cx, window, "s-new");
        choose(cx, window, &one);
        assert_eq!(folder_of_last(&backend), Some(one));
        assert!(
            has(cx, window, "chat-empty"),
            "a new session, the used one is kept"
        );
        assert_eq!(spawned(&backend), 4);
    }

    #[gpui_kit::test]
    fn the_side_panel_shows_the_active_sessions_folder(cx: &mut TestAppContext) {
        let (_dir, one, two) = folders();
        let window = open_in(cx, Stored::default(), None, no_accounts(), Some(one));
        pick(cx, window, "s-new");
        click(cx, window, "activity-files");
        assert_eq!(labels(cx, window, "Showing one"), 1);
        choose(cx, window, &two);
        assert_eq!(labels(cx, window, "Showing two"), 1);
        click_tab(cx, window, 0);
        assert_eq!(labels(cx, window, "Showing one"), 1);
        click_tab(cx, window, 1);
        assert_eq!(labels(cx, window, "Showing two"), 1);
        close_tab(cx, window, 1);
        assert_eq!(labels(cx, window, "Showing one"), 1, "the tab left");
    }

    #[gpui_kit::test]
    fn after_the_last_tab_closes_a_folder_starts_again(cx: &mut TestAppContext) {
        let (_dir, one, two) = folders();
        let backend = Stored::default();
        let window = open_in(cx, backend.clone(), None, no_accounts(), Some(one));
        click(cx, window, "chat-close");
        assert!(has(cx, window, "start-page"));
        assert_eq!(chats(cx, window).len(), 0);
        browse(cx, window, &two);
        assert!(!has(cx, window, "start-page"));
        assert_eq!(chats(cx, window).len(), 1);
        assert_eq!(folder_of_last(&backend), Some(two));
    }

    #[gpui_kit::test]
    fn the_folders_are_searched_and_taken_off_the_list(cx: &mut TestAppContext) {
        let (dir, one, two) = folders();
        let backend = Stored::default();
        let kept = Some(dir.path().join("layouts.json"));
        let window = open_in(cx, backend.clone(), kept, no_accounts(), Some(one.clone()));
        pick(cx, window, "s-new");
        choose(cx, window, &two);
        std::fs::remove_dir_all(&two).expect("taken away");
        let row = |folder: &Path| -> gpui_kit::ElementId {
            gpui_kit::ElementId::Name(format!("project-{}", folder.display()).into())
        };
        let listed = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                [&one, &two].map(|folder| window.try_find(row(folder)).is_some())
            })
            .expect("window")
        };
        let keys = |cx: &mut TestAppContext, text: &str, key: &str| {
            cx.update_window(window, |_, window, cx| {
                window.input(text, cx);
                window.press(key, cx);
            })
            .expect("window");
            cx.run_until_parked();
        };
        click(cx, window, "chat-project");
        assert_eq!(listed(cx), [true, true], "one away stays listed");
        keys(cx, "/tw", "o");
        assert_eq!(listed(cx), [false, true]);
        keys(cx, "", "enter");
        assert!(has(cx, window, "projects"), "one away is not opened");
        cx.update_window(window, |_, window, cx| window.right_click(row(&two), cx))
            .expect("window");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.within("popup-menu").click(0_usize, cx);
        })
        .expect("window");
        cx.run_until_parked();
        keys(cx, "", "escape");
        assert_eq!(listed(cx), [true, false], "off the list");
        keys(cx, "/on", "e");
        keys(cx, "", "enter");
        assert!(!has(cx, window, "projects"));
        assert_eq!(folder_of_last(&backend), Some(one));
    }

    #[gpui_kit::test]
    fn sessions_come_back_in_their_folders(cx: &mut TestAppContext) {
        let (dir, one, two) = folders();
        let layouts = dir.path().join("layouts.json");
        let kept = Some(layouts.clone());
        let before = open_in(
            cx,
            Stored::default(),
            kept,
            no_accounts(),
            Some(one.clone()),
        );
        pick(cx, before, "s-new");
        choose(cx, before, &two);
        pick(cx, before, "s-old");

        let backend = Stored::default();
        let after = open_in(
            cx,
            backend.clone(),
            Some(layouts.clone()),
            no_accounts(),
            None,
        );
        assert_eq!(spawned(&backend), 1, "the one shown; the other waits");
        click_tab(cx, after, 0);
        let resumed: Vec<_> = {
            let specs = backend.0.borrow();
            let resumed = specs.iter().map(|s| (s.resume.clone(), s.cwd.clone()));
            resumed.collect()
        };
        let expected = [("s-old", &two), ("s-new", &one)]
            .map(|(id, folder)| (Some(id.to_owned()), folder.clone()));
        assert_eq!(resumed, expected);

        // A folder that has a tab shows it instead of opening another.
        let again = Stored::default();
        open_in(cx, again.clone(), Some(layouts), no_accounts(), Some(one));
        assert_eq!(spawned(&again), 1);
    }
}
