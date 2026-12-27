//! Each bar of the chat and its items: one ticked shows, and one dragged to
//! another place, or moved from its menu, goes there.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, SharedString, TestSupportExt, WeakEntity, Window,
    component::{
        ActiveTheme, Disableable as _,
        checkbox::Checkbox,
        h_flex,
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        tooltip::Tooltip,
        v_flex,
    },
    div,
};

use super::panel::Shown;
use crate::{
    chat_view::ChatView,
    look::{ChatLook, Item, Spot},
    scale::ScaledText as _,
};

/// An item being dragged to another place.
#[derive(Clone, Copy)]
struct DraggedItem(Item);

impl Render for DraggedItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_0p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .text_sm()
            .child(self.0.label())
    }
}

pub(super) fn bars(
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> Vec<gpui_kit::AnyElement> {
    let bars = Spot::ALL.map(|spot| bar(spot, shown, view, cx));
    bars.into_iter()
        .map(IntoElement::into_any_element)
        .collect()
}

/// A bar's items in their order, then the hidden ones that go back to it.
fn bar(
    spot: Spot,
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let hidden = shown.look.hidden().into_iter();
    let hidden = hidden.filter(|item| item.usual_spot() == spot);
    let items = shown.look.items(spot).iter().copied().chain(hidden);
    let chips: Vec<_> = items
        .map(|item| chip(item, spot, shown, view, cx))
        .collect();
    let dropped = view.clone();
    v_flex()
        .gap_1()
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(spot.label()),
        )
        .child(
            h_flex()
                .id(SharedString::from(format!("chat-look-row-{}", spot.name())))
                .test_support()
                .min_h_8()
                .flex_wrap()
                .gap_1()
                .p_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .drag_over::<DraggedItem>(|row, _, _, cx| {
                    row.border_color(cx.theme().primary)
                        .bg(cx.theme().primary.opacity(0.08))
                })
                .on_drop(move |dragged: &DraggedItem, _, cx| {
                    let look = ChatLook::current(cx).moved(dragged.0, spot, None);
                    change(&dropped, look, cx);
                })
                .children(chips),
        )
}

/// One dropped on it goes before it, where the line on its left shows.
fn chip(
    item: Item,
    spot: Spot,
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let visible = shown.look.place(item).is_some();
    let lacking = shown.lacking.contains(&item);
    let note = if item.is_always_shown() {
        Some("Always shown: it says what the agent may do without asking.".to_owned())
    } else if lacking {
        let harness = crate::agent_title(shown.harness);
        Some(format!("{harness} has none, so its sessions leave it out."))
    } else {
        None
    };
    let (ticked, dropped, moved) = (view.clone(), view.clone(), view.clone());
    div()
        .id(SharedString::from(format!(
            "chat-look-chip-{}",
            item.name()
        )))
        .test_support()
        .px_1p5()
        .py_0p5()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .cursor_grab()
        .when(lacking, |chip| chip.text_color(theme.muted_foreground))
        .child(
            Checkbox::new(SharedString::from(format!(
                "chat-look-show-{}",
                item.name()
            )))
            .label(item.label())
            .checked(visible)
            .disabled(item.is_always_shown())
            .on_click(move |show: &bool, _, cx| {
                let look = ChatLook::current(cx);
                let look = if *show {
                    look.with(item)
                } else {
                    look.without(item)
                };
                change(&ticked, look, cx);
            }),
        )
        .when_some(note, |chip, note| {
            chip.tooltip(move |window, cx| Tooltip::new(note.clone()).build(window, cx))
        })
        .on_drag(DraggedItem(item), |dragged, _, _, cx| cx.new(|_| *dragged))
        .drag_over::<DraggedItem>(|chip, _, _, cx| {
            chip.border_l_4().border_color(cx.theme().primary)
        })
        .on_drop(move |dragged: &DraggedItem, _, cx| {
            cx.stop_propagation();
            let look = ChatLook::current(cx).moved(dragged.0, spot, Some(item));
            change(&dropped, look, cx);
        })
        .context_menu(move |menu, _, cx| moves(menu, item, &moved, cx))
}

/// Moves `item` without a drag: along its bar, or to another.
fn moves(menu: PopupMenu, item: Item, view: &WeakEntity<ChatView>, cx: &App) -> PopupMenu {
    let look = ChatLook::current(cx);
    let place = look.place(item);
    let last = place.is_none_or(|(spot, at)| at + 1 == look.items(spot).len());
    let first = place.is_none_or(|(_, at)| at == 0);
    let shift = |label: &'static str, later: bool| {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            let look = ChatLook::current(cx).shifted(item, later);
            change(&view, look, cx);
        })
    };
    let menu = menu
        .item(shift("Move left", false).disabled(first))
        .item(shift("Move right", true).disabled(last))
        .separator();
    Spot::ALL.into_iter().fold(menu, |menu, spot| {
        let view = view.clone();
        let label = SharedString::from(format!("Move to {}", spot.label().to_lowercase()));
        menu.item(
            PopupMenuItem::new(label)
                .checked(place.is_some_and(|(at, _)| at == spot))
                .on_click(move |_, _, cx| {
                    let look = ChatLook::current(cx).moved(item, spot, None);
                    change(&view, look, cx);
                }),
        )
    })
}

fn change(view: &WeakEntity<ChatView>, look: ChatLook, cx: &mut App) {
    let _ = view.update(cx, |_, cx| ChatView::change_look(look, cx));
}
