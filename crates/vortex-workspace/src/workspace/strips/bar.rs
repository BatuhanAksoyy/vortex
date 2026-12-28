//! The bar of tabs over a group of sessions.

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Context, Pixels, SharedString, Size, Window,
    base::Selectable as _,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        dock::{BasePanelView, ClosePanel, DragPanel, PanelHandle, TabGroupContext, ToggleZoom},
        h_flex,
        menu::DropdownMenu as _,
        tab::{Tab, TabBar},
    },
    div, px,
};
use vortex_chat::scale::ScaledButton as _;

use crate::{chat_panel::ChatPanel, tab_strip::TabStrip};

/// What follows the pointer while a tab is dragged.
const DRAGGED: Size<Pixels> = Size {
    width: px(140.),
    height: px(30.),
};

type Panel = Arc<dyn BasePanelView>;

#[derive(Default)]
pub(super) struct Bar(TabStrip);

impl Bar {
    pub(super) fn render(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let panels = group.panels().iter().enumerate();
        let tabs: Vec<Tab> = panels
            .map(|(ix, panel)| tab(group, (ix, panel), window, cx))
            .collect();
        let bar = TabBar::new("tab-bar")
            .children(tabs)
            .last_empty_space(after_the_last(group))
            .suffix(end(group, window, cx));
        let shown = group.active_panel().map(|panel| panel.view());
        let at = shown.as_ref().map(|it| (group.active_ix(), it.entity_id()));
        let chat = shown.and_then(|view| view.downcast::<ChatPanel>().ok());
        let wide = chat.and_then(|chat| chat.read(cx).name_width());
        self.0.render(bar, at, wide, window.current_view())
    }
}

fn tab(
    group: &TabGroupContext,
    (ix, panel): (usize, &Panel),
    window: &mut Window,
    cx: &mut App,
) -> Tab {
    let id = panel.panel_id(cx);
    let title = PanelHandle::of(panel).map(|panel| panel.title(window, cx));
    let close = group.is_panel_closable(id, cx).then(|| {
        let group = group.clone();
        Button::new(("close-tab", ix))
            .ghost()
            .row_icon(IconName::Close)
            .tab_stop(false)
            .on_click(move |_, window, cx| {
                // The tab under it is not chosen as it closes.
                cx.stop_propagation();
                group.close(id, window, cx);
            })
    });
    let drag = group.drag_panel(ix, cx).filter(|_| group.is_draggable());
    let (chosen, dropped_on) = (group.clone(), group.clone());
    let name = name_of(panel, cx);
    let line = cx.theme().drag_border;
    Tab::new()
        .children(title)
        .when_some(close, Tab::suffix)
        .selected(ix == group.active_ix())
        .on_click(move |_, window, cx| chosen.select_tab(ix, window, cx))
        .when_some(drag, |tab, drag| {
            tab.on_drag(drag, move |drag, offset, _, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
                drag.set_preview_size(DRAGGED);
                let name = name.clone();
                cx.new(|_| Dragged(name))
            })
        })
        .when(group.is_droppable(), |tab| {
            tab.drag_over::<DragPanel>(move |style, _, _, _| {
                style.border_l_2().border_r_0().border_color(line)
            })
            .on_drop(move |drag: &DragPanel, window, cx| {
                dropped_on.drop_panel(drag.clone(), Some(ix), true, window, cx);
            })
        })
}

/// The bar past its tabs, where a dragged one becomes the last.
fn after_the_last(group: &TabGroupContext) -> impl IntoElement + use<> {
    let last = group.panels().len().saturating_sub(1);
    let dropped_on = group.clone();
    div()
        .id("tab-bar-empty-space")
        // The bar gives it the room of what is in it, which is nothing.
        .h_8()
        .w_16()
        .when(group.is_droppable(), |space| {
            space
                .drag_over::<DragPanel>(|style, _, _, cx| style.bg(cx.theme().tokens.drop_target))
                .on_drop(move |drag: &DragPanel, window, cx| {
                    let own = drag.source() == dropped_on.node();
                    dropped_on.drop_panel(drag.clone(), own.then_some(last), false, window, cx);
                })
        })
}

/// The shown session's buttons, and the menu that has them as well.
fn end(group: &TabGroupContext, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let shown = group.active_panel().and_then(PanelHandle::of);
    let buttons = shown.and_then(|shown| shown.title_suffix(window, cx));
    let (zoomed, closable) = (group.is_zoomed(), group.is_closable());
    let zoom = if zoomed { "Zoom Out" } else { "Zoom In" };
    let back = zoomed.then(|| {
        let group = group.clone();
        Button::new("zoom-out")
            .ghost()
            .control_icon(IconName::Minimize)
            .tab_stop(false)
            .tooltip(zoom)
            .on_click(move |_, window, cx| group.toggle_zoom(window, cx))
    });
    let panel = shown.map(PanelHandle::panel);
    let menu = Button::new("menu")
        .icon(IconName::Ellipsis)
        .xsmall()
        .ghost()
        .tab_stop(false)
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
            let menu = match &panel {
                Some(panel) => panel.dropdown_menu(menu, window, cx).separator(),
                None => menu,
            };
            let menu = menu.menu(zoom, Box::new(ToggleZoom));
            if closable {
                menu.separator().menu("Close", Box::new(ClosePanel))
            } else {
                menu
            }
        });
    h_flex()
        .h_full()
        .px_2()
        .gap_1()
        .border_l_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().tokens.tab_bar)
        .children(buttons)
        .children(back)
        .child(menu)
}

/// What the tab of `panel` is called at the pointer that drags it.
fn name_of(panel: &Panel, cx: &App) -> SharedString {
    match panel.view().downcast::<ChatPanel>() {
        Ok(chat) => chat.read(cx).full_name(false, cx),
        Err(_) => "Session".into(),
    }
}

/// A tab at the pointer that drags it, with room for its name alone.
struct Dragged(SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id("drag-panel")
            .cursor_grab()
            .w(DRAGGED.width)
            .py_1()
            .px_3()
            .truncate()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .text_color(theme.tab_foreground)
            .bg(theme.tokens.tab_active)
            .opacity(0.75)
            .child(self.0.clone())
    }
}
