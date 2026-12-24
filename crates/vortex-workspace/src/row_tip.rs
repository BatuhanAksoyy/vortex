//! Tooltips on rows that also open a menu on a right click. The tooltip a
//! pointer has just asked for by resting on the row would otherwise come up
//! over the menu opened meanwhile.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, App, EmptyView, Global, MouseButton, MouseDownEvent, Pixels, Point, Window,
};

/// Where the right button was last pressed.
struct LastMenu(Point<Pixels>);

impl Global for LastMenu {}

/// `row` with the tooltip `build` makes, but not while the pointer still
/// rests where it opened a menu.
pub(crate) fn beside_menu<R: StatefulInteractiveElement>(
    row: R,
    build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
) -> R {
    // In the capture phase, as the menu keeps the press to itself.
    row.capture_any_mouse_down(|event: &MouseDownEvent, _, cx| {
        if event.button == MouseButton::Right {
            cx.set_global(LastMenu(event.position));
        }
    })
    .tooltip(move |window, cx| {
        let menu = cx.try_global::<LastMenu>();
        if menu.is_some_and(|menu| menu.0 == window.mouse_position()) {
            return cx.new(|_| EmptyView).into();
        }
        build(window, cx)
    })
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, time::Duration};

    use gpui_kit::{
        Context, Modifiers, TestAppContext, VisualTestContext,
        component::menu::ContextMenuExt as _, div, point, px,
    };

    use super::*;

    /// A row that fills the window and counts the tooltips it shows.
    struct Row(Rc<Cell<usize>>);

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let shown = self.0.clone();
            beside_menu(div().id("row").size_full(), move |_, cx| {
                shown.set(shown.get() + 1);
                cx.new(|_| EmptyView).into()
            })
            .context_menu(|menu, _, _| menu)
        }
    }

    fn tips_shown(cx: &mut TestAppContext, right_click: bool) -> usize {
        cx.update(gpui_kit::init);
        let shown = Rc::new(Cell::new(0));
        let row = Row(shown.clone());
        let options = gpui_kit::WindowOptions::default();
        let (window, _) = cx
            .update(|cx| gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| row)))
            .unwrap();
        cx.run_until_parked();
        let mut cx = VisualTestContext::from_window(window, cx);
        let place = point(px(50.), px(50.));
        cx.simulate_mouse_move(place, None, Modifiers::none());
        if right_click {
            cx.simulate_mouse_down(place, MouseButton::Right, Modifiers::none());
            cx.simulate_mouse_up(place, MouseButton::Right, Modifiers::none());
        }
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        shown.get()
    }

    #[gpui_kit::test]
    fn a_menu_opened_first_keeps_the_tooltip_away(cx: &mut TestAppContext) {
        assert_eq!(tips_shown(cx, true), 0);
    }

    #[gpui_kit::test]
    fn resting_on_the_row_shows_its_tooltip(cx: &mut TestAppContext) {
        assert_eq!(tips_shown(cx, false), 1);
    }
}
