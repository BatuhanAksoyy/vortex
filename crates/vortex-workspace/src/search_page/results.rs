//! The Search page's left side: the boxes, and what was found.

use std::ops::Range;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, HighlightStyle, Hsla, SharedString, StrikethroughStyle,
    StyledText, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{MoveDown, MoveUp},
        v_flex,
    },
    div, px, uniform_list,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_project::{Hit, MAX_HITS};

use super::{Row, SearchPage};
use crate::file_icon;

impl SearchPage {
    pub(super) fn render_results(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let list = uniform_list(
            "search-results",
            self.rows.len(),
            cx.processor(|this, range: Range<usize>, _, cx| this.render_rows(range, cx)),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        v_flex()
            .id("search-side")
            .test_support()
            .track_focus(&self.focus)
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(true, cx)))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(false, cx)))
            .size_full()
            .border_r_1()
            .border_color(theme.border)
            .child(self.render_boxes(cx))
            .child(self.summary(cx))
            .child(list)
    }

    /// What the results come to, in words.
    fn said(&self) -> String {
        if let Some(trouble) = &self.trouble {
            return trouble.clone();
        }
        let hits = self.found.hits.len();
        let files = self.rows.iter();
        let files = files.filter(|row| matches!(row, Row::File { .. })).count();
        let text = match (self.running.is_some(), hits) {
            (true, _) => return "Searching…".to_owned(),
            (false, 0) if self.finder.is_none() => return String::new(),
            (false, 0) => "No results.".to_owned(),
            (false, _) if self.found.truncated => {
                format!("The first {MAX_HITS} results, in {files} files.")
            }
            (false, _) => {
                let (matches, files) = (self.found.matches, count(files, "file"));
                let lines = count(hits, "line");
                format!("{} on {lines} in {files}.", count(matches, "result"))
            }
        };
        match self.found.skipped.as_slice() {
            [] => text,
            [one] => format!(
                "{text} {} is over 2 MB and was not searched.",
                vortex_sys::slashed(one)
            ),
            more => format!("{text} {} files over 2 MB were not searched.", more.len()),
        }
    }

    fn summary(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let text = self.said();
        let color = if self.trouble.is_some() {
            theme.danger
        } else {
            theme.muted_foreground
        };
        let said = div()
            .id("search-summary")
            .test_support()
            .aria_label(SharedString::from(text.clone()))
            .flex_1()
            .min_w_0()
            .text_caption()
            .text_color(color)
            .child(text);
        let undo = (!self.replaced.is_empty()).then(|| {
            Button::new("search-undo-replace")
                .ghost()
                .xsmall()
                .label("Undo Replace")
                .on_click(cx.listener(|this, _, window, cx| this.undo_replacing(window, cx)))
        });
        let add = (!self.found.hits.is_empty()).then(|| {
            Button::new("search-to-message")
                .ghost()
                .row_icon(Lucide::MessageSquarePlus)
                .tooltip("Add Results to Message")
                .on_click(cx.listener(|this, _, _, cx| this.add_to_message(cx)))
        });
        h_flex()
            .flex_none()
            .min_h_7()
            .gap_1()
            .pl_3()
            .pr_2()
            .child(said)
            .children(undo)
            .children(add)
    }

    fn render_rows(&self, range: Range<usize>, cx: &Context<Self>) -> Vec<AnyElement> {
        let rows = self.rows.get(range.clone()).unwrap_or_default();
        let with = self.boxes.with(cx);
        rows.iter()
            .zip(range)
            .map(|(row, at)| match *row {
                Row::File { first, count } => self.file_row(at, [first, count], with.is_some(), cx),
                Row::Hit(hit) => self.hit_row(hit, with.as_deref(), cx),
            })
            .collect()
    }

    fn file_row(
        &self,
        at: usize,
        [first, count]: [usize; 2],
        replacing: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let file = self.found.hits[first].path.clone();
        let path = vortex_sys::slashed(&file);
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let hover = theme.list_hover;
        let fold = Icon::new(if self.folded.contains(&file) {
            Lucide::ChevronRight
        } else {
            Lucide::ChevronDown
        });
        let replace = (replacing && self.no_replacing().is_none()).then(|| {
            let file = file.clone();
            Button::new(("search-replace-file", at))
                .ghost()
                .row_icon(Lucide::Replace)
                .tooltip("Replace in This File")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.replace_in(vec![file.clone()], window, cx);
                }))
        });
        h_flex()
            .id(("search-file", at))
            .test_support()
            .w_full()
            .h_7()
            .gap_1p5()
            .px_2()
            .text_sm()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_folded(file.clone(), cx)))
            .child(fold.xsmall().text_color(theme.muted_foreground))
            .child(file_icon::file(name, cx))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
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
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(count.to_string()),
            )
            .children(replace)
            .into_any_element()
    }

    /// A hit's line with its matches marked, each followed by what goes in
    /// its place.
    fn line(&self, found: &Hit, with: Option<&str>, cx: &Context<Self>) -> StyledText {
        let theme = cx.theme();
        let marked = |color: Hsla| HighlightStyle {
            background_color: Some(color.opacity(0.3)),
            ..HighlightStyle::default()
        };
        let Some((with, finder)) = with.zip(self.finder.as_ref()) else {
            let matches = found.matches.iter();
            let matches = matches.map(|at| (at.clone(), marked(theme.warning)));
            return StyledText::new(found.text.clone()).with_highlights(matches);
        };
        let taken_out = HighlightStyle {
            strikethrough: Some(StrikethroughStyle {
                thickness: px(1.0),
                color: None,
            }),
            ..marked(theme.danger)
        };
        let mut text = String::new();
        let mut marks = Vec::new();
        let mut from = 0;
        for at in &found.matches {
            text.push_str(&found.text[from..at.start]);
            let out = &found.text[at.clone()];
            marks.push((text.len()..text.len() + out.len(), taken_out));
            text.push_str(out);
            let new = finder.replacements(out, with).into_iter().next();
            let new = new.map_or_else(String::new, |(_, new)| new);
            if !new.is_empty() {
                marks.push((text.len()..text.len() + new.len(), marked(theme.success)));
                text.push_str(&new);
            }
            from = at.end;
        }
        text.push_str(&found.text[from..]);
        StyledText::new(text).with_highlights(marks)
    }

    fn hit_row(&self, hit: usize, with: Option<&str>, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let found = &self.found.hits[hit];
        let picked = self.picked == Some(hit);
        let hover = theme.list_hover;
        let text = self.line(found, with, cx);
        h_flex()
            .id(("search-hit", hit))
            .test_support()
            .w_full()
            .h_7()
            .gap_2()
            .pl_6()
            .pr_2()
            .text_sm()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .when(picked, |row| row.bg(theme.list_active))
            .on_click(cx.listener(move |this, _, window, cx| this.open(hit, window, cx)))
            .child(
                div()
                    .flex_none()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child((found.line + 1).to_string()),
            )
            .child(div().flex_1().min_w_0().truncate().child(text))
            .into_any_element()
    }
}

pub(super) fn count(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}
