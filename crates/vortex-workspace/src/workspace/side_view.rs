//! What the side panel draws around the page it shows.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, FontWeight, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, IconName,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _};

use super::Workspace;
use crate::{project::Project, side_panel::Page};

impl Workspace {
    pub(super) fn render_side(
        &self,
        project: &Entity<Project>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let shown = project.read(cx);
        let page = match self.side_panel.page {
            Page::Files => shown.files_page().clone().into_any_element(),
            Page::Git => shown.git_page().clone().into_any_element(),
            Page::Search => shown.search_page().clone().into_any_element(),
        };
        let right = self.side_on_right(cx);
        v_flex()
            .id("side-panel")
            .test_support()
            .size_full()
            .map(|panel| {
                if right {
                    panel.border_l_1()
                } else {
                    panel.border_r_1()
                }
            })
            .border_color(cx.theme().border)
            .child(self.render_side_header(shown, cx))
            .child(div().flex_1().min_h_0().child(page))
    }

    fn render_side_header(
        &self,
        project: &Project,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (title, list) = page_names(self.side_panel.page);
        let (icon, resize) = if self.side_maximized {
            (Lucide::Minimize, "Show the session")
        } else {
            (Lucide::Maximize, "Fill the window")
        };
        let has_diff =
            self.side_panel.page == Page::Git && project.git_page().read(cx).has_diff(cx);
        let button = |id, tooltip| Button::new(id).ghost().tooltip(tooltip);
        h_flex()
            .flex_none()
            .gap_1()
            .px_2()
            .h(BAR_HEIGHT)
            .border_b_1()
            .border_color(theme.border)
            .when(self.shows_detail(cx) || has_diff, |this| {
                this.child(
                    button("side-toggle-list", list)
                        .control_icon(Lucide::PanelLeft)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_list(cx))),
                )
            })
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .id("side-project")
                    .test_support()
                    .aria_label(gpui_kit::SharedString::from(format!(
                        "Showing {}",
                        project.name()
                    )))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .pl_1()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    // The tree has it over the files.
                    .when(self.side_panel.page != Page::Files, |it| {
                        it.child(project.name())
                    }),
            )
            .when(has_diff, |this| {
                this.child(
                    button("side-toggle-diff", "Show or hide the diff")
                        .control_icon(Lucide::PanelRight)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_diff(cx))),
                )
            })
            .child(
                button("side-maximize", resize)
                    .control_icon(icon)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_maximized(cx))),
            )
            .child(
                button("side-close", "Close panel")
                    .control_icon(IconName::Close)
                    .on_click(cx.listener(|this, _, window, cx| this.close_side(window, cx))),
            )
    }
}

/// What the panel's header calls `page`, and hiding its list.
const fn page_names(page: Page) -> (&'static str, &'static str) {
    match page {
        Page::Files => ("Files", "Show or hide the tree"),
        Page::Git => ("Changes", "Show or hide the list"),
        Page::Search => ("Search", "Show or hide the results"),
    }
}
