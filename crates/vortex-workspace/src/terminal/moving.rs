//! A terminal's tab dragged along its bar, or to another session's
//! terminals, its shell running on.

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, SharedString, Stateful, WeakEntity, Window, component::ActiveTheme, div,
};

use super::{TerminalPanel, TerminalTabs, TerminalTabsEvent};

/// A terminal's tab on its way to another place.
#[derive(Clone)]
pub(super) struct DraggedTerminal {
    panel: Entity<TerminalPanel>,
    from: WeakEntity<TerminalTabs>,
    label: SharedString,
}

impl Render for DraggedTerminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_0p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .text_sm()
            .child(self.label.clone())
    }
}

/// `cover` as the handle of `panel`'s tab, and as the place a dragged tab
/// lands before it.
pub(super) fn draggable(
    cover: Stateful<gpui_kit::Div>,
    panel: &Entity<TerminalPanel>,
    label: SharedString,
    cx: &Context<TerminalTabs>,
) -> Stateful<gpui_kit::Div> {
    let dragged = DraggedTerminal {
        panel: panel.clone(),
        from: cx.entity().downgrade(),
        label,
    };
    let before = panel.clone();
    cover
        .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
        .drag_over::<DraggedTerminal>(|this, _, _, cx| {
            this.border_l_2()
                .border_color(cx.theme().primary)
                .bg(cx.theme().primary.opacity(0.12))
        })
        .on_drop(
            cx.listener(move |this, dragged: &DraggedTerminal, window, cx| {
                cx.stop_propagation();
                this.take(dragged, Some(&before), window, cx);
            }),
        )
}

/// `element`, the terminals, as the place a dragged tab lands last.
pub(super) fn landing(
    element: Stateful<gpui_kit::Div>,
    cx: &Context<TerminalTabs>,
) -> Stateful<gpui_kit::Div> {
    element.on_drop(cx.listener(|this, dragged: &DraggedTerminal, window, cx| {
        this.take(dragged, None, window, cx);
    }))
}

impl TerminalTabs {
    /// Puts the dragged tab before `before`, or last, and shows it. From
    /// another session's terminals it is taken from there and numbered
    /// anew, as the agent calls tabs by their numbers.
    fn take(
        &mut self,
        dragged: &DraggedTerminal,
        before: Option<&Entity<TerminalPanel>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = &dragged.panel;
        if before == Some(panel) {
            return;
        }
        let active = self.tabs.get(self.active).cloned();
        if let Some(at) = self.tabs.iter().position(|tab| tab == panel) {
            self.tabs.remove(at);
        } else {
            let Some(from) = dragged.from.upgrade() else {
                return;
            };
            from.update(cx, |from, cx| from.remove(panel, window, cx));
            self.adopt(panel, window, cx);
        }
        let at = before
            .and_then(|before| self.tabs.iter().position(|tab| tab == before))
            .unwrap_or(self.tabs.len());
        self.tabs.insert(at, panel.clone());
        self.active = at;
        self.show_active(active.as_ref());
        self.focus_content(window, cx);
        cx.emit(TerminalTabsEvent::Changed);
        cx.notify();
    }

    /// Takes `panel` over from another session's terminals.
    fn adopt(
        &mut self,
        panel: &Entity<TerminalPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let number = self.next;
        self.next += 1;
        panel.update(cx, |panel, cx| panel.renumber(number, cx));
        Self::follow(panel, window, cx);
    }
}
