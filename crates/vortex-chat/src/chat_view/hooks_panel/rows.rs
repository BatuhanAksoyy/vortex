//! The hooks' rows, the question before one the project shares is taken
//! out, and the line that puts the last one back.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Hsla, SharedString, TestSupportExt, WeakEntity,
    component::{
        ActiveTheme, Disableable, Icon,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
};
use vortex_agent::Hook;

use super::{ChatView, Shown};
use crate::{
    hook_list::scope_label,
    scale::{ScaledButton as _, ScaledText as _},
};

/// What runs, over what it matches and where it is kept.
pub(super) fn hook_row(
    hook: &Hook,
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let key = hook_key(hook);
    let detail = detail(hook);
    let row = h_flex()
        .id(SharedString::from(format!("hook-{key}")))
        .test_support()
        .aria_label(SharedString::from(hook.text.clone()))
        .gap_2()
        .py_1()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_caption()
                        .font_family(theme.mono_font_family.clone())
                        .when(hook.disabled, |this| {
                            this.text_color(theme.muted_foreground)
                        })
                        .child(hook.text.clone()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("hook-detail-{key}")))
                        .test_support()
                        .aria_label(SharedString::from(detail.clone()))
                        .truncate()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(detail),
                ),
        )
        .when(hook.stored.is_some() && shown.locked.is_none(), |this| {
            this.child(row_actions(hook, &key, shown.busy, view))
        });
    let asking = shown.asking.as_ref() == Some(hook);
    v_flex()
        .child(row)
        .when(asking, |this| this.child(question(hook, view, cx)))
}

/// Asks before a hook everyone in the project runs is taken out.
fn question(hook: &Hook, view: &WeakEntity<ChatView>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (removed, remove_view, keep_view) = (hook.clone(), view.clone(), view.clone());
    v_flex()
        .id("hook-question")
        .test_support()
        .gap_1()
        .p_2()
        .mb_1()
        .rounded(theme.radius)
        .bg(theme.muted)
        .child(div().text_caption().child(
            "This hook is in the project's shared settings (.claude/settings.json), \
             so removing it takes it from everyone who works on the project.",
        ))
        .child(
            h_flex()
                .gap_1()
                .child(
                    Button::new("hook-remove-shared")
                        .danger()
                        .control()
                        .label("Remove hook")
                        .on_click(move |_, _, cx| {
                            let _ =
                                remove_view.update(cx, |view, cx| view.remove_hook(&removed, cx));
                        }),
                )
                .child(
                    Button::new("hook-keep")
                        .ghost()
                        .control()
                        .label("Cancel")
                        .on_click(move |_, _, cx| {
                            let _ = keep_view.update(cx, ChatView::keep_hook);
                        }),
                ),
        )
}

/// Says that `hook` is out, with a button that puts it back.
pub(super) fn removed(
    hook: &Hook,
    view: &WeakEntity<ChatView>,
    muted: Hsla,
) -> impl IntoElement + use<> {
    let view = view.clone();
    h_flex()
        .id("hook-removed")
        .test_support()
        .gap_1()
        .text_caption()
        .text_color(muted)
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(format!("Removed {}", hook.text)),
        )
        .child(
            Button::new("hook-undo")
                .ghost()
                .control()
                .flex_none()
                .label("Undo")
                .on_click(move |_, _, cx| {
                    let _ = view.update(cx, ChatView::undo_hook_removal);
                }),
        )
}

/// What the hook matches, where it is kept, and why it may not run. A hook
/// in a settings file is named by scope; others by the agent's own words.
fn detail(hook: &Hook) -> String {
    let source = hook.stored.as_ref().map_or_else(
        || hook.source.clone(),
        |stored| scope_label(stored.scope).to_owned(),
    );
    [
        (!hook.matcher.is_empty()).then(|| hook.matcher.clone()),
        Some(source),
        (hook.kind != "command").then(|| hook.kind.clone()),
        hook.disabled.then(|| "Not running".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// Edit, for a command hook (the only kind the form writes), and remove.
fn row_actions(
    hook: &Hook,
    key: &str,
    busy: bool,
    view: &WeakEntity<ChatView>,
) -> impl IntoElement + use<> {
    let (edited, removed) = (hook.clone(), hook.clone());
    let (edit_view, remove_view) = (view.clone(), view.clone());
    h_flex()
        .flex_none()
        .when(hook.kind == "command", |this| {
            this.child(
                Button::new(SharedString::from(format!("hook-edit-{key}")))
                    .ghost()
                    .row_icon(Icon::new(gpui_kit::assets::IconName::Pencil))
                    .tooltip("Edit hook")
                    .disabled(busy)
                    .on_click(move |_, window, cx| {
                        let _ =
                            edit_view.update(cx, |view, cx| view.edit_hook(&edited, window, cx));
                    }),
            )
        })
        .child(
            Button::new(SharedString::from(format!("hook-remove-{key}")))
                .ghost()
                .row_icon(Icon::new(gpui_kit::assets::IconName::Trash))
                .tooltip("Remove hook")
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    let _ = remove_view.update(cx, |view, cx| view.remove_hook(&removed, cx));
                }),
        )
}

/// Names a row by what makes the hook unique: the same command may run on
/// several events, matchers or settings files.
fn hook_key(hook: &Hook) -> String {
    format!(
        "{}-{}-{}-{}",
        hook.event, hook.matcher, hook.source, hook.text
    )
}
