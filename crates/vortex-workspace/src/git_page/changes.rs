//! The Git page's left side under its header: the changes in one section per
//! area.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, App, ClickEvent, Context, FontWeight, SharedString, TestSupportExt,
    Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, Theme, h_flex, menu::ContextMenuExt as _, tooltip::Tooltip, v_flex,
    },
    div,
};
use vortex_chat::scale::{ScaledIcon as _, ScaledText as _};
use vortex_git::{Area, Change, Counts, Status};

use super::GitPage;
use crate::{file_icon, repo_status::kind_color, row_tip};

struct Section {
    area: Area,
    id: &'static str,
    title: &'static str,
}

const SECTIONS: [Section; 4] = [
    section(Area::Conflicted, "conflicted", "Merge conflicts"),
    section(Area::Staged, "staged", "Staged"),
    section(Area::Unstaged, "unstaged", "Not staged"),
    section(Area::Untracked, "untracked", "Untracked"),
];

const fn section(area: Area, id: &'static str, title: &'static str) -> Section {
    Section { area, id, title }
}

/// A section lists no more rows than this: an unignored build folder would
/// otherwise lay out thousands.
const MAX_ROWS: usize = 300;

impl GitPage {
    pub(super) fn render_changes(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let status = self.repo.read(cx).status();
        let rows = status.map_or_else(Vec::new, |status| self.rows(status, cx));
        let none = match self.repo.read(cx).reading() {
            None => Some("Reading the repository…"),
            Some(Ok(status)) if status.changes.is_empty() => {
                Some("Nothing has changed since the last commit.")
            }
            Some(_) => None,
        };
        v_flex()
            .id("git-changes")
            .test_support()
            .flex_initial()
            .min_h_0()
            .w_full()
            .child(self.render_header(status, cx))
            .when(status.is_some(), |this| {
                this.child(self.render_commit_box(cx))
            })
            .child(
                v_flex()
                    .id("git-change-list")
                    .test_support()
                    .track_focus(&self.list_focus)
                    .track_scroll(&self.list_scroll)
                    .on_key_down(cx.listener(Self::on_list_key))
                    .flex_initial()
                    .min_h_0()
                    .pb_2()
                    .overflow_y_scroll()
                    .text_sm()
                    .children(none.map(|told| {
                        div()
                            .id("git-no-changes")
                            .test_support()
                            .aria_label(told)
                            .px_3()
                            .py_2()
                            .text_color(theme.muted_foreground)
                            .child(told)
                    }))
                    .children(rows),
            )
    }

    /// The section headings and, under the open ones, their changes, as
    /// direct children of the list so each can be scrolled to.
    fn rows(&self, status: &Status, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for section in SECTIONS {
            let Section { area, id, .. } = section;
            let in_area = |change: &&Change| change.area == area;
            let count = status.changes.iter().filter(in_area).count();
            if count == 0 {
                continue;
            }
            rows.push(self.heading(&section, count, cx));
            if self.collapsed.contains(&area) {
                continue;
            }
            let shown = status.changes.iter().filter(in_area).take(MAX_ROWS);
            rows.extend(shown.map(|change| self.row(id, change, status.counts(change), cx)));
            if count > MAX_ROWS {
                rows.push(more(count - MAX_ROWS, cx));
            }
        }
        rows
    }

    /// Scrolls to `change`'s row, counting the headings above it.
    pub(super) fn scroll_to(&self, change: &Change, cx: &Context<Self>) {
        let changes = self.ordered(cx);
        let mut row = 0;
        for Section { area, .. } in SECTIONS {
            let section: Vec<&Change> = changes.iter().filter(|c| c.area == area).collect();
            if section.is_empty() {
                continue;
            }
            row += 1;
            if area == change.area {
                row += section.iter().position(|c| *c == change).unwrap_or(0);
                break;
            }
            if !self.collapsed.contains(&area) {
                row += section.len().min(MAX_ROWS) + usize::from(section.len() > MAX_ROWS);
            }
        }
        self.list_scroll.scroll_to_item(row);
    }

    fn heading(&self, section: &Section, count: usize, cx: &Context<Self>) -> AnyElement {
        let &Section { area, id, title } = section;
        let theme = cx.theme();
        let chevron = if self.collapsed.contains(&area) {
            Lucide::ChevronRight
        } else {
            Lucide::ChevronDown
        };
        h_flex()
            .id(SharedString::from(format!("git-section-{id}")))
            .test_support()
            .aria_label(SharedString::from(format!("{title}, {count}")))
            .flex_none()
            .gap_1p5()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_section(area, cx)))
            .child(
                Icon::new(chevron)
                    .in_row()
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(count.to_string()),
            )
            .children(self.discard_all_button(id, area, cx))
            .child(self.stage_all_button(id, area, cx))
            .into_any_element()
    }

    fn row(
        &self,
        section: &str,
        change: &Change,
        counts: Option<Counts>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let path = vortex_sys::slashed(&change.path);
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let selected = self.selected.as_ref() == Some(change);
        let color = kind_color(change.kind, theme);
        let hover = theme.list_hover;
        let picked = change.clone();
        let tip = tip(change, &path);
        h_flex()
            .id(SharedString::from(format!("git-change-{section}-{path}")))
            .test_support()
            .group(super::committing::ROW_GROUP)
            .aria_label(SharedString::from(path.clone()))
            .flex_none()
            .gap_2()
            .pl_2()
            .pr_1()
            .py_0p5()
            .border_l_2()
            .border_color(gpui_kit::transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .when(selected, |this| {
                this.bg(theme.list_active).border_color(theme.primary)
            })
            .map(|row| row_tip::beside_menu(row, tip))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.focus(window, cx);
                this.select(Some(picked.clone()), cx);
                // The second click of a double click goes to the file.
                if event.click_count() >= 2 {
                    this.open_change(&picked, cx);
                } else {
                    this.go_to_diff(cx);
                }
            }))
            .context_menu(self.change_menu(change, cx))
            .child(letter(change, color, theme))
            .child(file_icon::file(name, cx))
            .child(
                div()
                    .flex_none()
                    .max_w_2_3()
                    .truncate()
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(folder.to_owned()),
            )
            .children(counts.map(|counts| line_counts(counts, theme)))
            .child(self.row_buttons(&format!("{section}-{path}"), change, selected, cx))
            .into_any_element()
    }
}

/// The change's kind as a letter in its color.
fn letter(change: &Change, color: gpui_kit::Hsla, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .w_5()
        .text_center()
        .text_caption()
        .font_weight(FontWeight::BOLD)
        .rounded(theme.radius)
        .bg(color.opacity(0.15))
        .text_color(color)
        .child(change.kind.letter().to_string())
}

/// What the row's letter means, and the whole path.
pub(super) fn tip(
    change: &Change,
    path: &str,
) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> + 'static {
    let kind = change.kind.label();
    let tip: SharedString = match &change.original {
        Some(original) => format!("{kind}: {} → {path}", original.display()),
        None => format!("{kind}: {path}"),
    }
    .into();
    move |window, cx| Tooltip::new(tip.clone()).build(window, cx)
}

fn more(hidden: usize, cx: &App) -> AnyElement {
    div()
        .flex_none()
        .px_3()
        .py_1()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(format!("{hidden} more not shown"))
        .into_any_element()
}

/// `+12 −3`, leaving out a side with none.
pub(crate) fn line_counts(counts: Counts, theme: &Theme) -> impl IntoElement + use<> {
    let side = |sign: &str, lines: usize, color| {
        (lines > 0).then(|| div().text_color(color).child(format!("{sign}{lines}")))
    };
    h_flex()
        .flex_none()
        .gap_1()
        .text_caption()
        .children(side("+", counts.added, theme.success))
        .children(side("−", counts.removed, theme.danger))
}
