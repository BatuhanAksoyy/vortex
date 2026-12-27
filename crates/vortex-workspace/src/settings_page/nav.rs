//! The list of pages at the settings page's left, with the search over them
//! all, and what the page beside it holds for either.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, SharedString, Subscription,
    TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, IconName, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, px,
};
use vortex_chat::scale::{ScaledButton as _, ScaledIcon as _};
use vortex_settings::Section;

use super::{SettingsPage, extras::foot_words, rows::Row};

const NAV_WIDTH: f32 = 220.;

/// One of the pages: Vortex's own sections, then the harnesses in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Section(Section),
    Harness(usize),
}

pub(super) struct Nav {
    pub(super) page: Page,
    focus: FocusHandle,
    search: Entity<InputState>,
    /// Lists only what is set at the tab's scope.
    changed_only: bool,
    _search: Subscription,
}

impl Nav {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsPage>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search settings"));
        let subscription = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            page: Page::Section(Section::Appearance),
            focus: cx.focus_handle().tab_stop(true),
            search,
            changed_only: false,
            _search: subscription,
        }
    }
}

impl SettingsPage {
    fn pages(&self) -> Vec<Page> {
        let sections = Section::ALL.into_iter().map(Page::Section);
        let harnesses = (0..self.harnesses.len()).map(Page::Harness);
        sections.chain(harnesses).collect()
    }

    pub(super) fn page_title(&self, page: Page) -> &'static str {
        match page {
            Page::Section(section) => section.title(),
            Page::Harness(index) => self.harness_title(index),
        }
    }

    pub(super) fn go_to(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        self.nav.page = page;
        self.nav.changed_only = false;
        self.undo = None;
        let search = self.nav.search.clone();
        search.update(cx, |search, cx| search.set_value("", window, cx));
        cx.notify();
    }

    fn on_nav_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.nav.focus.is_focused(window) {
            return;
        }
        let pages = self.pages();
        let at = pages.iter().position(|page| *page == self.nav.page);
        let at = at.unwrap_or_default();
        let to = match event.keystroke.key.as_str() {
            "up" => at.saturating_sub(1),
            "down" => at + 1,
            "home" => 0,
            "end" => pages.len().saturating_sub(1),
            _ => return,
        };
        cx.stop_propagation();
        if let Some(page) = pages.get(to) {
            self.go_to(*page, window, cx);
        }
    }

    pub(super) fn render_nav(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let searching = self.searching(cx);
        let focused = self.nav.focus.is_focused(window);
        let entries = self.pages().into_iter().map(|page| {
            let current = page == self.nav.page && !searching;
            nav_entry(page, self.page_title(page), current, focused, cx)
        });
        v_flex()
            .flex_none()
            .w(px(NAV_WIDTH))
            .h_full()
            .min_h_0()
            .p_2()
            .gap_2()
            .border_r_1()
            .border_color(theme.border)
            .rounded_bl(theme.radius_lg)
            .bg(theme.sidebar)
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .id("settings-search")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&self.nav.search)
                                    .small()
                                    .cleanable(true)
                                    .prefix(Icon::new(IconName::Search).in_row()),
                            ),
                    )
                    .child(
                        Button::new("settings-changed")
                            .ghost()
                            .control_icon(Lucide::ListFilter)
                            .selected(self.nav.changed_only)
                            .tooltip("Show only changed settings")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.nav.changed_only ^= true;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("settings-nav")
                    .test_support()
                    .aria_label("Settings pages")
                    .track_focus(&self.nav.focus)
                    .on_key_down(cx.listener(Self::on_nav_key))
                    .flex_1()
                    .min_h_0()
                    .gap_0p5()
                    .overflow_y_scroll()
                    .children(entries),
            )
    }

    /// Whether the page lists what a search or the filter finds.
    fn searching(&self, cx: &gpui_kit::App) -> bool {
        self.nav.changed_only || !self.nav.search.read(cx).value().trim().is_empty()
    }

    /// The page picked, or what the search and the filter find on each.
    pub(super) fn render_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = if self.searching(cx) {
            self.render_found(window, cx)
        } else {
            let page = self.nav.page;
            let mut shown: Vec<AnyElement> = Self::page_lead(page, cx).into_iter().collect();
            shown.push(self.render_page(page, &self.rows(page, cx), window, cx));
            shown.extend(self.page_foot(page, cx));
            shown
        };
        // Named by the page, so another one starts at its top.
        v_flex()
            .id(SharedString::from(format!("settings-{:?}", self.nav.page)))
            .flex_1()
            .min_w_0()
            .h_full()
            .p_4()
            .gap_4()
            .overflow_y_scroll()
            .children(shown)
            .into_any_element()
    }

    /// What the search and the filter find, under the pages it is on.
    fn render_found(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let query = self.nav.search.read(cx).value().trim().to_lowercase();
        let changed_only = self.nav.changed_only;
        let finds = |row: &Row| row.matches(&query) && (!changed_only || row.set_here);
        let mut shown = Vec::new();
        for page in self.pages() {
            let mut rows = self.rows(page, cx);
            rows.retain(finds);
            let foot = !changed_only && foot_words(page).contains(&query);
            if rows.is_empty() && !foot {
                continue;
            }
            shown.push(self.render_page(page, &rows, window, cx));
            shown.extend(foot.then(|| self.page_foot(page, cx)).flatten());
        }
        if shown.is_empty() {
            shown.push(none_found(changed_only, cx));
        }
        shown
    }

    /// `rows` of `page` under its name, with what takes them all back.
    fn render_page(
        &mut self,
        page: Page,
        rows: &[Row],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let heading = h_flex()
            .justify_between()
            .min_h_7()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.page_title(page)),
            )
            .children(self.render_reset(page, rows, cx));
        let rows: Vec<AnyElement> = rows
            .iter()
            .map(|row| self.render_row(row, window, cx))
            .collect();
        v_flex()
            .gap_2()
            .child(heading)
            .children(rows)
            .into_any_element()
    }
}

fn nav_entry(
    page: Page,
    title: &'static str,
    current: bool,
    focused: bool,
    cx: &Context<SettingsPage>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let hover = theme.secondary.opacity(0.5);
    let id = format!("settings-nav-{}", title.to_lowercase().replace(' ', "-"));
    h_flex()
        .id(SharedString::from(id))
        .test_support()
        .aria_label(title)
        .flex_none()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(if current && focused {
            theme.ring
        } else {
            gpui_kit::transparent_black()
        })
        .text_sm()
        .cursor_pointer()
        .when(current, |it| {
            it.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
        })
        .hover(move |style| style.bg(hover))
        .child(Icon::new(icon(page)).in_row())
        .child(title)
        .on_click(cx.listener(move |this, _, window, cx| this.go_to(page, window, cx)))
}

fn none_found(changed_only: bool, cx: &Context<SettingsPage>) -> AnyElement {
    div()
        .id("settings-none")
        .test_support()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(if changed_only {
            "No changed settings match."
        } else {
            "No settings match the search."
        })
        .into_any_element()
}

fn icon(page: Page) -> Lucide {
    match page {
        Page::Section(section) => match section {
            Section::Appearance => Lucide::Palette,
            Section::Editor => Lucide::SquareCode,
            Section::Files => Lucide::Folder,
            Section::Terminal => Lucide::SquareTerminal,
            Section::Layout => Lucide::PanelsTopLeft,
            Section::Chat => Lucide::MessageSquare,
            Section::Git => Lucide::GitBranch,
            Section::Remote => Lucide::Smartphone,
            Section::Updates => Lucide::CircleArrowUp,
        },
        Page::Harness(_) => Lucide::Bot,
    }
}
