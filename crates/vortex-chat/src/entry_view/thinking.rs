//! A thought of the model's: a line saying how long it thought and about
//! how many tokens it took, which opens to the summary of what it thought.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, TestSupportExt,
    component::{ActiveTheme, text::TextView},
    div,
};

use crate::clock;

use super::{EntryContext, links, timeline_row, toggle};

pub(super) fn render(
    text: &str,
    tokens: u64,
    took: Option<Duration>,
    context: &EntryContext,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    // The CLI streams blank lines around a summary, which would show as a
    // gap under it.
    let text = text.trim();
    let has_words = !text.is_empty();
    let expanded = context.toggled && has_words;
    let arrow = match (has_words, expanded) {
        (false, _) => "",
        (true, true) => " ▾",
        (true, false) => " ▸",
    };
    let line = div()
        .id(("thinking", context.id))
        .test_support()
        .italic()
        .text_color(muted)
        .child(format!("{}{arrow}", label(tokens, took)))
        .when(has_words, |line| {
            line.cursor_pointer().on_click(toggle(context))
        });
    timeline_row(muted, context, cx)
        .child(line)
        .when(expanded, |this| {
            // Markdown, as the agents write it: Codex sums each thought up
            // in a bold line.
            let words = TextView::markdown(("thinking-text", context.id), text.to_owned());
            this.child(
                div()
                    .italic()
                    .text_color(muted)
                    .child(links::handle(words, context.view).selectable(true)),
            )
        })
        .into_any_element()
}

/// `Thought for 4.2s · ~310 tokens`; the tokens are the CLI's estimate.
pub(crate) fn label(tokens: u64, took: Option<Duration>) -> String {
    let time = took.map_or_else(
        || "Thinking".to_owned(),
        |took| format!("Thought for {}", clock::took(took)),
    );
    if tokens == 0 {
        return time;
    }
    format!("{time} · ~{tokens} tokens")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thought_says_how_long_and_how_much() {
        assert_eq!(label(0, None), "Thinking");
        assert_eq!(label(214, None), "Thinking · ~214 tokens");
        assert_eq!(
            label(214, Some(Duration::from_millis(1154))),
            "Thought for 1.2s · ~214 tokens"
        );
        assert_eq!(
            label(0, Some(Duration::from_secs(75))),
            "Thought for 1m 15s"
        );
    }
}
