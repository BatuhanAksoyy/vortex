//! How the sessions' dock looks: as the library draws it, but for the bar of
//! tabs. The library's own scrolls to a tab only as another is chosen, and
//! keeps to itself where it scrolled to, so in a strip that got narrower the
//! shown tab would stay out of sight.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, AnyView, App, Axis, Div, Stateful, Window,
    base::ResizeHandleContext,
    component::dock::{
        DockAreaRenderer, DockSkin, DropIndicator, NodeId, TabGroupContext, TabGroupRenderer,
    },
};

use super::bar::Bar;

pub(super) struct Look(pub(super) Rc<DockSkin>);

impl DockAreaRenderer for Look {
    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.0.split_frame(node, axis, window, cx)
    }

    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.0.render_split_handle(handle, window, cx)
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(Group {
            bar: Bar::default(),
            rest: self.0.tab_group_renderer(),
        })
    }
}

/// One group of tabs.
struct Group {
    bar: Bar,
    rest: Rc<dyn TabGroupRenderer>,
}

impl TabGroupRenderer for Group {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.rest.frame(group, window, cx)
    }

    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.rest.content_frame(group, window, cx)
    }

    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.bar.render(group, window, cx)
    }

    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.rest.render_active_panel(panel, group, window, cx)
    }

    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.rest.render_drop_indicator(indicator, window, cx)
    }
}
