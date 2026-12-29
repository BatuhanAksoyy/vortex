//! UI integration tests: real keystrokes through the production keymap.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
#[path = "common/project.rs"]
mod project;

#[cfg(test)]
mod workspace {
    use std::time::Duration;

    use gpui_kit::test::{TestAppContextExt, TestQueryExt, TestWindowExt};
    use gpui_kit::{AppContext as _, TestAppContext, px};

    use super::project::*;

    mod arranging;
    mod beside_chat;
    mod browser_panel;
    mod editor_tab_menu;
    mod menus;
    mod middle_click;
    mod narrow_tabs;
    mod narrow_window;
    mod phone_pages;
    mod phone_session;
    mod picking;
    mod remote_setup;
    mod searching;
    mod split_terminals;
    mod terminal_programs;
    mod two_windows;
    mod updates;
    #[gpui_kit::test]
    async fn ctrl_p_opens_quick_open_and_enter_opens_the_file(cx: &mut TestAppContext) {
        let dir = project();
        let root = vortex_sys::canonical(dir.path()).expect("canonical root");
        let (window, workspace) = open_workspace(cx, root.clone());
        let any_window = window.into();

        cx.update_window(any_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("quick-open").is_none());
            window.press(&primary("p"), cx);
        })
        .expect("window");
        cx.wait_for(any_window, Duration::from_secs(2), |window, _| {
            window.try_find("quick-open").is_some()
        })
        .await;

        cx.update_window(any_window, |_, window, cx| window.input("main", cx))
            .expect("window");
        cx.run_until_parked();
        cx.update_window(any_window, |_, window, cx| window.press("enter", cx))
            .expect("window");
        cx.run_until_parked();

        let active = cx.update(|cx| workspace.read(cx).active_file(cx));
        assert_eq!(active, Some(root.join("src/main.rs")));
        let editor_height = cx
            .update_window(any_window, |_, window, cx| {
                window.render_frame(cx);
                window.find_by_label("Editor main.rs").bounds().size.height
            })
            .expect("window");
        assert!(
            editor_height > px(600.),
            "editor does not fill its pane: {editor_height:?}"
        );
    }

    #[gpui_kit::test]
    fn command_palette_runs_the_selected_command(cx: &mut TestAppContext) {
        let dir = project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        assert!(!has(cx, window, "quick-open"));

        press(cx, window, &primary("shift-p"));
        type_text(cx, window, "Go to file");
        press(cx, window, "enter");

        assert!(has(cx, window, "quick-open"));
    }

    #[gpui_kit::test]
    fn clicking_the_close_button_of_the_last_tab_closes_it(cx: &mut TestAppContext) {
        let dir = project();
        let root = vortex_sys::canonical(dir.path()).expect("canonical root");
        let (window, workspace) = open_workspace(cx, root.clone());
        let window = window.into();
        press(cx, window, &primary("p"));
        type_text(cx, window, "README");
        press(cx, window, "enter");
        assert_eq!(
            cx.update(|cx| workspace.read(cx).active_file(cx)),
            Some(root.join("README.md"))
        );

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("close-editor-tab", 0_u64), cx);
        })
        .expect("window");
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| workspace.read(cx).active_file(cx)), None);
        assert!(!has(cx, window, "editor-pane"));
        assert!(has(cx, window, "files-tree"), "the tree has the page");
    }

    #[gpui_kit::test]
    fn close_editor_keeps_a_tab_with_unsaved_changes(cx: &mut TestAppContext) {
        let dir = project();
        let root = vortex_sys::canonical(dir.path()).expect("canonical root");
        let (window, workspace) = open_workspace(cx, root.clone());
        let window = window.into();
        let active = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).active_file(cx));

        press(cx, window, &primary("p"));
        type_text(cx, window, "README");
        press(cx, window, "enter");
        assert_eq!(active(cx), Some(root.join("README.md")));

        type_text(cx, window, "edit");
        press(cx, window, &primary("w"));
        assert_eq!(
            active(cx),
            Some(root.join("README.md")),
            "dirty tab closed without asking"
        );

        press(cx, window, "escape");
        press(cx, window, &primary("s"));
        press(cx, window, &primary("w"));
        assert_eq!(active(cx), None);
        let saved = std::fs::read_to_string(root.join("README.md")).expect("read");
        assert!(saved.contains("edit"), "{saved}");
    }

    #[gpui_kit::test]
    fn the_activity_bar_shows_a_page_beside_the_chat(cx: &mut TestAppContext) {
        let dir = project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        assert!(has(cx, window, "chat"));
        assert!(!has(cx, window, "side-panel"));
        click(cx, window, "activity-files");
        assert!(has(cx, window, "files-tree"));
        assert!(has(cx, window, "chat"), "beside it");
        click(cx, window, "activity-git");
        assert!(has(cx, window, "git-page"));
        assert!(!has(cx, window, "files-tree"));
        click(cx, window, "side-maximize");
        assert!(!has(cx, window, "chat"), "the panel fills the window");
        click(cx, window, "side-maximize");
        assert!(has(cx, window, "chat"));
        click(cx, window, "activity-git");
        assert!(!has(cx, window, "side-panel"), "closed by its own button");
    }

    #[gpui_kit::test]
    fn a_panel_closed_while_it_fills_the_window_reopens_filling_it(cx: &mut TestAppContext) {
        let dir = project();
        let (window, workspace) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        let show_chat = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| {
                workspace.update(cx, |workspace, cx| workspace.show_chat(window, cx));
            })
            .expect("window");
        };
        click(cx, window, "activity-git");
        click(cx, window, "side-maximize");
        click(cx, window, "side-close");
        assert!(has(cx, window, "chat"));
        show_chat(cx);
        click(cx, window, "activity-git");
        assert!(has(cx, window, "side-panel"));
        assert!(!has(cx, window, "chat"), "it fills the window again");
        show_chat(cx);
        assert!(has(cx, window, "chat"), "the open panel makes room");
    }

    #[gpui_kit::test]
    fn the_file_tree_opens_a_file(cx: &mut TestAppContext) {
        let dir = project();
        let root = vortex_sys::canonical(dir.path()).expect("canonical root");
        let (window, workspace) = open_workspace(cx, root.clone());
        let window = window.into();
        press(cx, window, &primary("shift-e"));
        assert!(!has(cx, window, "editor-pane"));
        let width = |cx: &mut TestAppContext| {
            let [side, ..] = bounds(cx, window, ["side-panel", "files-tree", "chat"]);
            side.size.width
        };
        let alone = width(cx);
        click_label(cx, window, "src");
        click_label(cx, window, "main.rs");
        assert!(width(cx) > alone, "with room for the file");
        let active = cx.update(|cx| workspace.read(cx).active_file(cx));
        assert_eq!(active, Some(root.join("src/main.rs")));
        assert!(has(cx, window, "editor-pane"));
    }

    #[gpui_kit::test]
    async fn the_file_tree_marks_changes(cx: &mut TestAppContext) {
        let dir = changed_project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        click(cx, window, "activity-files");
        cx.wait_for(window, Duration::from_secs(5), |window, _| {
            window.try_find("file-mark-README.md").is_some()
        })
        .await;
        assert!(has(cx, window, "file-mark-src"));
        click_label(cx, window, "src");
        assert!(has(cx, window, "file-mark-src/main.rs"));
        // Listing the files again keeps the folder open.
        std::fs::write(dir.path().join("new.txt"), "new\n").expect("write");
        click(cx, window, "files-refresh");
        cx.wait_for(window, Duration::from_secs(5), |window, _| {
            window.try_find("file-mark-new.txt").is_some()
        })
        .await;
        assert!(has(cx, window, "file-mark-src/main.rs"));
    }

    #[gpui_kit::test]
    fn the_side_panel_is_hidden_and_folds_its_list(cx: &mut TestAppContext) {
        let dir = project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        click(cx, window, "activity-files");
        assert!(!has(cx, window, "side-toggle-list"), "nothing beside it");
        click_label(cx, window, "README.md");
        click(cx, window, "side-toggle-list");
        assert!(!has(cx, window, "files-tree"), "folded");
        assert!(has(cx, window, "editor-pane"));
        click(cx, window, "side-toggle-list");
        assert!(has(cx, window, "files-tree"));
        press(cx, window, &primary("b"));
        assert!(has(cx, window, "activity-bar"), "the bar stays");
        assert!(!has(cx, window, "side-panel"));
        click(cx, window, "toggle-side-panel");
        assert!(has(cx, window, "files-tree"), "open as it was");
        click(cx, window, "side-close");
        assert!(!has(cx, window, "side-panel"));
    }

    #[gpui_kit::test]
    fn the_gear_and_cmd_comma_open_the_settings_page(cx: &mut TestAppContext) {
        let dir = project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        assert!(has(cx, window, "activity-settings"));
        press(cx, window, &primary(","));
        assert!(has(cx, window, "settings-page"));
        assert!(has(cx, window, "settings-preview-appearance"), "a sample");
        assert!(has(cx, window, "chat"), "the work stays under it");
        let [page, chat, _] = bounds(cx, window, ["settings-dialog", "chat", "activity-bar"]);
        assert!(
            page.left() < chat.right() && chat.left() < page.right(),
            "over the work: {page:?} {chat:?}"
        );
        press(cx, window, "escape");
        assert!(!has(cx, window, "settings-page"));
        assert!(has(cx, window, "chat"));
    }

    #[gpui_kit::test]
    async fn the_notes_of_a_new_release_show_over_the_work_until_closed(cx: &mut TestAppContext) {
        let dir = project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        let notes = "### Added\n\n- A changelog after each update";
        cx.update_window(window, |_, window, cx| {
            vortex_workspace::show_whats_new(notes.to_owned(), window, cx);
        })
        .expect("window");
        cx.run_until_parked();
        let shown = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find("whats-new").label().map(str::to_owned)
        });
        assert_eq!(shown.expect("window").as_deref(), Some(notes));
        assert!(has(cx, window, "chat"), "the work stays under it");
        click(cx, window, "whats-new-close");
        cx.wait_for(window, Duration::from_secs(2), |window, _| {
            window.try_find("whats-new").is_none()
        })
        .await;
    }

    #[gpui_kit::test]
    async fn an_update_is_told_in_a_notice_that_opens_the_notes(cx: &mut TestAppContext) {
        let dir = project();
        let (window, _) = open_workspace(cx, dir.path().to_path_buf());
        let window = window.into();
        let notes = "### Added\n\n- A changelog after each update";
        cx.update_window(window, |_, window, cx| {
            vortex_workspace::announce_whats_new(notes.to_owned(), window, cx);
        })
        .expect("window");
        // The notice slides in.
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("window");
        assert!(has(cx, window, "whats-new-open"), "a button in the notice");
        assert!(!has(cx, window, "whats-new"), "no dialog over the work yet");
        click(cx, window, "whats-new-open");
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("window");
        assert!(has(cx, window, "whats-new"), "the notes open");
        click(cx, window, "whats-new-close");
        cx.wait_for(window, Duration::from_secs(2), |window, _| {
            window.try_find("whats-new-open").is_none()
        })
        .await;
    }

    #[gpui_kit::test]
    fn split_editor_moves_the_file_beside_the_editor(cx: &mut TestAppContext) {
        let dir = project();
        let root = vortex_sys::canonical(dir.path()).expect("canonical root");
        let (window, workspace) = open_workspace(cx, root.clone());
        let window = window.into();
        press(cx, window, &primary("shift-e"));
        click_label(cx, window, "src");
        click_label(cx, window, "main.rs");
        press(cx, window, &primary("\\"));
        assert!(has(cx, window, "files-aside"), "the editor is split");
        assert!(
            has(cx, window, "files-empty"),
            "the first pane is left empty"
        );
        let active = cx.update(|cx| workspace.read(cx).active_file(cx));
        assert_eq!(
            active,
            Some(root.join("src/main.rs")),
            "and the file beside it"
        );
        click_label(cx, window, "README.md");
        let active = cx.update(|cx| workspace.read(cx).active_file(cx));
        assert_eq!(active, Some(root.join("README.md")));
    }

    /// What the elements `id` say of themselves.
    pub(crate) fn says(
        cx: &mut TestAppContext,
        window: gpui_kit::AnyWindowHandle,
        id: impl Into<gpui_kit::ElementId>,
    ) -> Vec<String> {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let found = window.find_all(id);
            let labels = found.iter().filter_map(|found| found.label());
            labels.map(str::to_owned).collect()
        })
        .expect("window")
    }

    /// Where the elements `ids` were drawn, in a frame rendered now.
    fn bounds(
        cx: &mut TestAppContext,
        window: gpui_kit::AnyWindowHandle,
        ids: [&'static str; 3],
    ) -> [gpui_kit::Bounds<gpui_kit::Pixels>; 3] {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            ids.map(|id| window.find(id).bounds())
        })
        .expect("window")
    }
}
