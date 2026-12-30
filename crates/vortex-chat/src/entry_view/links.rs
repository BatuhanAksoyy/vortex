//! Markdown file links belong in the chat's project editor. Every markdown
//! view in the chat takes this handler: without one a relative path goes to
//! the system as a URL, which macOS refuses with error -50. It also gives
//! every code block its copy button.

mod answer;
mod target;

pub(crate) use answer::{Answer, Answers, find_file};
pub use target::{FileLink, LinkTarget, decoded, link_target};

use crate::{chat_view::ChatView, scale::ScaledText as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    StyleRefinement, WeakEntity,
    component::{
        ActiveTheme as _,
        clipboard::Clipboard,
        h_flex,
        text::{TextView, TextViewStyle},
    },
    px,
};

pub(crate) fn handle(text: TextView, view: &WeakEntity<ChatView>) -> TextView {
    let view = view.clone();
    copyable_code(text).on_link_click(move |target, _, _, cx| match link_target(target) {
        LinkTarget::File(file) => {
            let _ = view.update(cx, |view, cx| {
                let (path, line) = file.under(view.cwd());
                view.open_file_at(path, line, cx);
            });
        }
        LinkTarget::Web => cx.open_url(target),
        LinkTarget::Nothing => {}
    })
}

/// Each code block with its language and a copy button in a line over it,
/// as the block alone names only the language there.
fn copyable_code(text: TextView) -> TextView {
    let under_the_line = StyleRefinement::default().pt(px(32.));
    text.style(TextViewStyle::default().code_block(under_the_line))
        .code_block_actions(|block, _, cx| {
            let lang = block.lang().filter(|lang| !lang.is_empty());
            h_flex()
                .gap_1()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .children(lang)
                .child(
                    Clipboard::new("copy-code")
                        .tooltip("Copy")
                        .value(block.code()),
                )
        })
}
