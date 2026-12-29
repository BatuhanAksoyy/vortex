//! The tree's own side of the Files page: its header, with what acts on the
//! whole tree, over the tree itself.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, FontWeight, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{ActiveTheme, h_flex, v_flex},
    div,
};
use vortex_chat::scale::BAR_HEIGHT;

use super::{FilesChanged, FilesPage};
use crate::{
    bar_commands::{self, BarCommand},
    missing_session::not_available,
};

/// What the folder's name needs beside the header's commands.
const NAME_REMS: f32 = 5.;

impl FilesPage {
    pub(super) fn tree_on_right(&self, cx: &App) -> bool {
        let settings = crate::config::window_settings(Some(&self.root), cx);
        settings.layout.file_tree == vortex_settings::Side::Right
    }

    fn header(&self, cx: &Context<Self>) -> impl IntoElement {
        let name = self.root.file_name().unwrap_or(self.root.as_os_str());
        h_flex()
            .id("files-header")
            .test_support()
            .relative()
            .child(self.room.measure(cx.entity_id()))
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
            .child(bar_commands::render(
                "files-more",
                &self.room,
                NAME_REMS,
                Self::commands(cx),
                cx,
            ))
    }

    /// What acts on the whole tree, the most used first.
    fn commands(cx: &Context<Self>) -> Vec<BarCommand> {
        let command = |id, icon, label, act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let page = cx.entity().downgrade();
            BarCommand::new(id, icon, label, move |window, cx| {
                let _ = page.update(cx, |this, cx| act(this, window, cx));
            })
        };
        vec![
            command(
                "files-new-file",
                Lucide::FilePlus,
                "New file…",
                |this, window, cx| this.ask_new_file(&this.target(cx), window, cx),
            ),
            command(
                "files-new-folder",
                Lucide::FolderPlus,
                "New folder…",
                |this, window, cx| this.ask_new_folder(&this.target(cx), window, cx),
            ),
            command("files-refresh", Lucide::RefreshCw, "Refresh", |_, _, cx| {
                cx.emit(FilesChanged);
            }),
            command(
                "files-collapse-all",
                Lucide::CopyMinus,
                "Collapse all folders",
                |this, _, cx| this.collapse_all(cx),
            ),
        ]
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
