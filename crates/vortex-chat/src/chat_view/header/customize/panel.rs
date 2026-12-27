//! The panel that changes the chats' look, over the chat whose button was
//! pressed: each item is ticked to show it and dragged to its place, the
//! usage meter reads one limit or both, and the harness takes a color. The
//! bars themselves show each change at once.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Context, Global, SharedString, TestSupportExt, WeakEntity, Window,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        popover::Popover,
        tooltip::Tooltip,
        v_flex,
    },
    div, px, rgb,
};

use super::chips;
use crate::{
    chat_view::{ChatEvent, ChatView, StripPanel},
    look::{ChatLook, HARNESS_COLORS, Item, UsageShown},
    scale::ScaledButton as _,
    spinner::Brand,
};

const WIDTH: f32 = 380.;
/// The most of the window's height the panel takes before it scrolls.
const MOST_HEIGHT: f32 = 0.8;

/// The look before its layout was reset, while that can be undone.
struct BeforeReset(ChatLook);

impl Global for BeforeReset {}

#[derive(Clone)]
pub(super) struct Shown {
    pub look: ChatLook,
    pub harness: &'static str,
    /// What this chat's harness does not have.
    pub lacking: Vec<Item>,
    can_undo: bool,
}

impl ChatView {
    pub(in crate::chat_view) fn customize_button(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let open = self.is_open(StripPanel::Look);
        let shown = Shown {
            look: ChatLook::current(cx).clone(),
            harness: self.backend.name(),
            lacking: self.lacking(),
            can_undo: cx.has_global::<BeforeReset>(),
        };
        let trigger = Button::new("chat-customize")
            .ghost()
            .control_icon(Lucide::PenLine)
            .selected(open)
            .tooltip("Customize session");
        let opener = view.clone();
        Popover::new("chat-customize-popover")
            .anchor(Anchor::TopRight)
            .trigger(trigger)
            .open(open)
            .on_open_change(move |open, _, cx| {
                let _ = opener.update(cx, |view, cx| view.set_look_open(*open, cx));
            })
            .content(move |_, window, cx| panel(&shown, &view, window, cx))
    }

    fn set_look_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.show_panel(StripPanel::Look, open);
        if !open && cx.has_global::<BeforeReset>() {
            cx.remove_global::<BeforeReset>();
        }
        cx.notify();
    }

    fn lacking(&self) -> Vec<Item> {
        let features = self.backend.features();
        let mut lacking = Vec::new();
        if !features.extensions {
            lacking.extend([Item::Skills, Item::Hooks, Item::Mcp]);
        }
        if !features.prompt_cache {
            lacking.push(Item::Cache);
        }
        lacking
    }

    /// Shows `look` in every chat at once, and hands it to the window to
    /// keep in the settings.
    pub(super) fn change_look(look: ChatLook, cx: &mut Context<Self>) {
        if cx.has_global::<BeforeReset>() {
            cx.remove_global::<BeforeReset>();
        }
        cx.set_global(look.clone());
        cx.refresh_windows();
        cx.emit(ChatEvent::LookChanged(look));
    }

    fn reset_layout(cx: &mut Context<Self>) {
        let before = ChatLook::current(cx).clone();
        Self::change_look(before.with_usual_layout(), cx);
        cx.set_global(BeforeReset(before));
    }

    fn undo_reset(cx: &mut Context<Self>) {
        if let Some(BeforeReset(before)) = cx.try_global::<BeforeReset>() {
            Self::change_look(before.clone(), cx);
        }
    }
}

fn panel(
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let most = window.viewport_size().height * MOST_HEIGHT;
    let brand = Brand::of(shown.harness);
    v_flex()
        .id("chat-look-panel")
        .test_support()
        .w(px(WIDTH))
        .max_h(most)
        .overflow_y_scroll()
        .gap_2()
        .text_sm()
        .child(title(view))
        .children(chips::bars(shown, view, cx))
        .child(labelled("Usage shows", usage_choice(&shown.look, view)))
        .child(labelled(
            brand.title(),
            color_choice(&shown.look, brand, view, cx),
        ))
        .child(reset(shown, view))
}

fn title(view: &WeakEntity<ChatView>) -> impl IntoElement + use<> {
    let view = view.clone();
    h_flex().justify_between().child("Customize session").child(
        Button::new("chat-look-done")
            .ghost()
            .control()
            .label("Done")
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |view, cx| view.set_look_open(false, cx));
            }),
    )
}

fn reset(shown: &Shown, view: &WeakEntity<ChatView>) -> impl IntoElement + use<> {
    let button = |id, label, act: fn(&mut Context<ChatView>)| {
        let view = view.clone();
        Button::new(id)
            .ghost()
            .control()
            .label(label)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |_, cx| act(cx));
            })
    };
    h_flex()
        .gap_1()
        .child(button(
            "chat-look-reset",
            "Reset layout",
            ChatView::reset_layout,
        ))
        .when(shown.can_undo, |this| {
            this.child(button("chat-look-undo", "Undo", ChatView::undo_reset))
        })
}

fn usage_choice(look: &ChatLook, view: &WeakEntity<ChatView>) -> AnyElement {
    let (view, current) = (view.clone(), look.usage);
    Button::new("chat-look-usage")
        .outline()
        .small()
        .label(current.label())
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            UsageShown::ALL.into_iter().fold(menu, |menu, usage| {
                let view = view.clone();
                menu.item(
                    PopupMenuItem::new(usage.label())
                        .checked(usage == current)
                        .on_click(move |_, _, cx| {
                            let look = ChatLook {
                                usage,
                                ..ChatLook::current(cx).clone()
                            };
                            let _ = view.update(cx, |_, cx| ChatView::change_look(look, cx));
                        }),
                )
            })
        })
        .into_any_element()
}

fn color_choice(
    look: &ChatLook,
    brand: Brand,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> AnyElement {
    let current = look.color(brand);
    let own = std::iter::once((None, "Its own"));
    let offered = own.chain(
        HARNESS_COLORS
            .iter()
            .map(|(color, name)| (Some(*color), *name)),
    );
    let swatches = offered.map(|(color, name)| {
        let shown = color.map_or_else(|| brand.own_color(cx), |color| rgb(color).into());
        let view = view.clone();
        div()
            .id(SharedString::from(format!(
                "chat-look-color-{}",
                name.to_lowercase()
            )))
            .test_support()
            .size(px(18.))
            .rounded_full()
            .bg(shown)
            .border_2()
            .border_color(if color == current {
                cx.theme().foreground
            } else {
                cx.theme().border
            })
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
            .on_click(move |_, _, cx| {
                let look = ChatLook::current(cx).colored(brand, color);
                let _ = view.update(cx, |_, cx| ChatView::change_look(look, cx));
            })
    });
    h_flex().gap_1p5().children(swatches).into_any_element()
}

fn labelled(label: &'static str, element: AnyElement) -> impl IntoElement {
    h_flex()
        .gap_3()
        .child(
            div()
                .id(SharedString::from(format!("chat-look-label-{label}")))
                .test_support()
                .aria_label(label)
                .w(px(100.))
                .flex_none()
                .child(label),
        )
        .child(element)
}
