//! The tree's own side of the Files page: its header, with what acts on the
//! whole tree, over the tree itself.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, FontWeight, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _};

use super::{FilesChanged, FilesPage};
use crate::missing_session::not_available;

impl FilesPage {
    pub(super) fn tree_on_right(&self, cx: &App) -> bool {
        let settings = crate::config::window_settings(Some(&self.root), cx);
        settings.layout.file_tree == vortex_settings::Side::Right
    }

    fn header(&self, cx: &Context<Self>) -> impl IntoElement {
        let name = self.root.file_name().unwrap_or(self.root.as_os_str());
        let button = |id, icon, tooltip| {
            let button = Button::new(id).ghost();
            button.control_icon(icon).tooltip(tooltip)
        };
        h_flex()
            .id("files-header")
            .test_support()
            .flex_none()
            .gap_0p5()
            .pl_3()
            .pr_1()
            .h(BAR_HEIGHT)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name.to_string_lossy().into_owned()),
            )
            .child(
                button("files-new-file", Lucide::FilePlus, "New File…").on_click(cx.listener(
                    |this, _, window, cx| this.ask_new_file(&this.target(cx), window, cx),
                )),
            )
            .child(
                button("files-new-folder", Lucide::FolderPlus, "New Folder…").on_click(
                    cx.listener(|this, _, window, cx| {
                        this.ask_new_folder(&this.target(cx), window, cx);
                    }),
                ),
            )
            .child(
                button("files-refresh", Lucide::RefreshCw, "Refresh")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FilesChanged))),
            )
            .child(
                button(
                    "files-collapse-all",
                    Lucide::CopyMinus,
                    "Collapse All Folders",
                )
                .on_click(cx.listener(|this, _, _, cx| this.collapse_all(cx))),
            )
    }

    fn gone_note(&self, cx: &Context<Self>) -> impl IntoElement {
        let said = SharedString::from(not_available(&self.root));
        div()
            .id("files-gone")
            .test_support()
            .aria_label(said.clone())
            .p_3()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(said)
    }

    pub(super) fn side(&self, cx: &Context<Self>) -> impl IntoElement {
        let right = self.tree_on_right(cx);
        v_flex()
            .id("files-tree")
            .test_support()
            .size_full()
            .map(|tree| {
                if right {
                    tree.border_l_1()
                } else {
                    tree.border_r_1()
                }
            })
            .border_color(cx.theme().border)
            .on_key_down(cx.listener(Self::on_tree_key))
            .child(self.header(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .py_1()
                    .track_focus(&self.tree_stop)
                    .map(|side| {
                        if self.gone {
                            side.child(self.gone_note(cx))
                        } else {
                            side.child(self.render_tree(cx))
                        }
                    }),
            )
    }
}
