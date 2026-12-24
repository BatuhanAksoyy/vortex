//! A row of the list: a command, its keys and what changes them.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt,
    assets::IconName as Lucide,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
        h_flex,
        kbd::Kbd,
        v_flex,
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{Listed, ShortcutsPage, recording::Asked};
use crate::keys::{chords, worded};

impl ShortcutsPage {
    pub(super) fn render_row(&self, listed: Listed, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let command = listed.id;
        let asked = self.asked.as_ref().filter(|it| it.command == command);
        h_flex()
            .id(SharedString::from(format!("shortcut-{command}")))
            .test_support()
            .px_3()
            .py_1()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(listed.label))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(command),
                    ),
            )
            .map(|row| match asked {
                Some(asked) => row.child(render_asked(asked, cx)),
                None => self.render_keys_and_buttons(row, command, cx),
            })
            .into_any_element()
    }

    fn render_keys_and_buttons<R: ParentElement>(
        &self,
        row: R,
        command: &'static str,
        cx: &Context<Self>,
    ) -> R {
        let recording = self.recording.as_ref();
        let recording = recording.filter(|recording| recording.command == command);
        let keys = self.keys(command, cx);
        let buttons = RowState {
            recording: recording.is_some(),
            bound: !keys.is_empty(),
            changed: vortex_keymap::changes(&self.user, command),
        };
        let shown = match recording.map(|recording| recording.first.as_deref()) {
            Some(first) => render_pressing(first, cx),
            None => render_keys(&keys, cx),
        };
        row.child(shown).child(row_buttons(command, buttons, cx))
    }
}

/// Which commands lose their keys, and whether they are to.
fn render_asked(asked: &Asked, cx: &Context<ShortcutsPage>) -> impl IntoElement + use<> {
    let keys = worded(&asked.keys.replace('+', "-"));
    let used = asked.clashes.iter().map(|clash| {
        if worded(&clash.keys) == keys {
            clash.label.to_owned()
        } else {
            format!("{} ({})", clash.label, worded(&clash.keys))
        }
    });
    let used = used.collect::<Vec<_>>().join(" and ");
    let told: SharedString = format!("{keys} is used by {used}.").into();
    h_flex()
        .id("shortcut-asked")
        .test_support()
        .aria_label(told.clone())
        .gap_2()
        .child(div().text_sm().text_color(cx.theme().warning).child(told))
        .child(
            Button::new("shortcut-replace")
                .primary()
                .control()
                .label("Replace")
                .on_click(cx.listener(|this, _, _, cx| this.replace(cx))),
        )
        .child(
            Button::new("shortcut-keep")
                .outline()
                .control()
                .label("Cancel")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.asked = None;
                    cx.notify();
                })),
        )
}

fn render_pressing(first: Option<&str>, cx: &Context<ShortcutsPage>) -> AnyElement {
    let text = first.map_or_else(
        || "Press the keys, or Escape".to_owned(),
        |first| format!("{}, or a second press…", worded(&first.replace('+', "-"))),
    );
    div()
        .text_sm()
        .text_color(cx.theme().primary)
        .child(text)
        .into_any_element()
}

/// The keys: one after the other with "then" between, one or the other with
/// "or".
fn render_keys(keys: &[String], cx: &Context<ShortcutsPage>) -> AnyElement {
    let word = |text: &'static str| {
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    };
    if keys.is_empty() {
        return word("—");
    }
    let mut shown = Vec::new();
    for (ix, keys) in keys.iter().enumerate() {
        if ix > 0 {
            shown.push(word("or"));
        }
        for (ix, chord) in chords(keys).into_iter().enumerate() {
            shown.extend((ix > 0).then(|| word("then")));
            shown.push(Kbd::new(chord).into_any_element());
        }
    }
    h_flex().gap_1().children(shown).into_any_element()
}

struct RowState {
    recording: bool,
    bound: bool,
    changed: bool,
}

fn row_buttons(
    command: &'static str,
    RowState {
        recording,
        bound,
        changed,
    }: RowState,
    cx: &Context<ShortcutsPage>,
) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .gap_0p5()
        .child(
            Button::new(SharedString::from(format!("shortcut-change-{command}")))
                .ghost()
                .control_icon(Lucide::Pencil)
                .tooltip("Change Keys")
                .when(!recording, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| this.record(command, cx)))
                }),
        )
        .when(bound, |row| {
            row.child(
                Button::new(SharedString::from(format!("shortcut-remove-{command}")))
                    .ghost()
                    .control_icon(Lucide::Trash)
                    .tooltip("Remove Keys")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.write(|user| vortex_keymap::rebind(user, command, None), cx);
                    })),
            )
        })
        .when(changed, |row| {
            row.child(
                Button::new(SharedString::from(format!("shortcut-reset-{command}")))
                    .ghost()
                    .control()
                    .label("Reset")
                    .tooltip("Back to the Default Keys")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.write(|user| vortex_keymap::reset(user, command), cx);
                    })),
            )
        })
}
