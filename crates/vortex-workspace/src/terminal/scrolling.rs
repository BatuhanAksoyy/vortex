//! Going through what scrolled away: the wheel, the bar at the right edge,
//! and the way back to the newest line.

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Pixels, Point, ScrollEvent, Size, Window,
    assets::IconName as Lucide,
    component::{
        button::Button,
        scroll::{Scrollbar, ScrollbarHandle},
    },
    div, point, px, size,
};
use vortex_chat::scale::ScaledButton as _;
use vortex_terminal::{Button as MouseButton, MouseAction, Scroller};

use super::TerminalPanel;

/// The terminal's lines as a scrollbar sees them.
#[derive(Clone)]
struct Lines {
    scroller: Scroller,
    bounds: Bounds<Pixels>,
    height: Pixels,
}

impl Lines {
    fn tall(&self, lines: usize) -> Pixels {
        self.height * f32::from(u16::try_from(lines).unwrap_or(u16::MAX))
    }
}

impl ScrollbarHandle for Lines {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn offset(&self) -> Point<Pixels> {
        let at = self.scroller.position();
        point(px(0.), -self.tall(at.history - at.up.min(at.history)))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let above = (-offset.y / self.height).round().max(0.);
        let above = usize::from(px(above));
        let history = self.scroller.position().history;
        self.scroller.scroll_to(history.saturating_sub(above));
    }

    fn content_size(&self) -> Size<Pixels> {
        let at = self.scroller.position();
        size(self.bounds.size.width, self.tall(at.history + at.lines))
    }
}

impl TerminalPanel {
    pub(super) fn scrollbar(&self) -> Option<Scrollbar> {
        let scroller = self.terminal()?.scroller();
        (scroller.position().history > 0).then(|| {
            Scrollbar::vertical(&Lines {
                scroller,
                bounds: self.grid.bounds,
                height: self.grid.line_height(),
            })
        })
    }

    /// While scrolled up: how much came since, and the way back down.
    pub(super) fn render_new_lines(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let at = self.terminal()?.scroller().position();
        let label = match (at.up, at.new) {
            (0, _) => return None,
            (_, 0) => "Newest Line".to_owned(),
            (_, 1) => "1 New Line Below".to_owned(),
            (_, new) => format!("{new} New Lines Below"),
        };
        let button = Button::new("terminal-new-lines")
            .control()
            .icon(Lucide::ArrowDown)
            .label(label)
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(terminal) = this.terminal() {
                    terminal.scroller().scroll_to(0);
                    cx.notify();
                }
            }));
        Some(
            div()
                .absolute()
                .bottom_2()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(button),
        )
    }

    pub(super) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let height = f32::from(self.grid.line_height());
        self.scrolled += f32::from(event.delta.pixel_delta(self.grid.line_height()).y);
        let lines = (self.scrolled / height).trunc();
        if lines == 0. {
            return;
        }
        self.scrolled -= lines * height;
        // Wheels move a few lines at a time, far from the limits.
        let whole = i32::try_from(usize::from(px(lines.abs()))).unwrap_or(0);
        let wheel = if lines > 0. {
            MouseButton::WheelUp
        } else {
            MouseButton::WheelDown
        };
        let action = MouseAction::Press(wheel);
        if self.tell_program(action, event.position, event.modifiers) {
            for _ in 1..whole {
                self.tell_program(action, event.position, event.modifiers);
            }
            return;
        }
        if let Some(terminal) = self.terminal() {
            terminal.scroll(if lines > 0. { whole } else { -whole });
            cx.notify();
        }
    }
}
