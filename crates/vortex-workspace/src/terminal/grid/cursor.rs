//! The cursor, and the text an input method composes at it.

use gpui_kit::{
    App, BorderStyle, Bounds, Pixels, SharedString, Window, fill, outline, point, px, size,
};
use vortex_terminal::{Cursor, CursorShape, Decoration, Ink, Style};

use super::{Drawing, Grid, PADDING, cells};

const BAR: f32 = 2.;

impl Grid {
    /// The cell the cursor was last seen at, in the window, beside which the
    /// input method shows what there is to choose from.
    pub(in crate::terminal) fn cursor_bounds(&self) -> Bounds<Pixels> {
        let (line, column) = self.cursor;
        let from = point(
            px(PADDING) + self.cell_width * cells(column),
            px(PADDING) + self.line_height * cells(line),
        );
        Bounds::new(
            self.bounds.origin + from,
            size(self.cell_width, self.line_height),
        )
    }
}

impl Drawing {
    pub(super) fn paint_cursor(&self, window: &mut Window, cx: &mut App) {
        if self.shown.focused && !self.shown.composing.is_empty() {
            self.paint_composing(self.shown.composing.clone(), window, cx);
        } else if let Some(cursor) = &self.shown.screen.cursor {
            self.paint_shape(cursor, window, cx);
        }
    }

    /// Over what stands after the cursor, and moved left where it would run
    /// out of the screen.
    fn paint_composing(&self, text: SharedString, window: &mut Window, cx: &mut App) {
        let style = Style {
            foreground: Ink::Foreground,
            decoration: Decoration::Underline,
            ..plain_style()
        };
        let run = self.run(&text, &style, self.palette.foreground);
        let shaped = window
            .text_system()
            .shape_line(text, self.font_size, &[run], None);
        let (line, column) = self.cursor;
        let mut place = self.cell(line, column, 1);
        place.size.width = shaped.width + px(BAR);
        let right = window.content_mask().bounds.right() - px(PADDING);
        place.origin.x = place
            .origin
            .x
            .min(right - place.size.width)
            .max(self.origin.x);
        window.paint_quad(fill(place, self.palette.background));
        self.paint_line(&shaped, place.origin, window, cx);
        let end = point(place.right() - px(BAR), place.origin.y);
        let beam = Bounds::new(end, size(px(BAR), place.size.height));
        window.paint_quad(fill(beam, self.palette.cursor));
    }

    /// A block shows the character under it in the background's color; it
    /// is hollow while the keyboard is elsewhere.
    fn paint_shape(&self, cursor: &Cursor, window: &mut Window, cx: &mut App) {
        let width = if cursor.wide { 2 } else { 1 };
        let place = self.cell(cursor.line, cursor.column, width);
        let color = self.palette.cursor;
        let bar = px(BAR);
        match (cursor.shape, self.shown.focused) {
            (CursorShape::Block, true) => {
                window.paint_quad(fill(place, color));
                let ink = self.palette.background;
                let shaped = self.shape(&cursor.text, &plain_style(), ink, window);
                self.paint_line(&shaped, place.origin, window, cx);
            }
            (CursorShape::Block, false) => {
                window.paint_quad(outline(place, color, BorderStyle::Solid));
            }
            (CursorShape::Beam, _) => {
                let beam = size(bar, place.size.height);
                window.paint_quad(fill(Bounds::new(place.origin, beam), color));
            }
            (CursorShape::Underline, _) => {
                let at = point(place.origin.x, place.bottom() - bar);
                window.paint_quad(fill(Bounds::new(at, size(place.size.width, bar)), color));
            }
        }
    }
}

fn plain_style() -> Style {
    Style {
        foreground: Ink::Background,
        background: Ink::Background,
        bold: false,
        italic: false,
        faint: false,
        decoration: Decoration::None,
    }
}
