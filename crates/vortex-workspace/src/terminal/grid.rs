//! Drawing the screen: a cell per character in the theme's monospace font,
//! colored by the theme where the program leaves color to the terminal.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, Context, Entity, Font, Hsla, Pixels, Point, Rgba,
    ShapedLine, SharedString, StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window,
    canvas,
    component::{ActiveTheme, Theme},
    fill, outline, point, px, size,
};
use vortex_terminal::{
    Cursor, CursorShape, Decoration, Ink, Screen, Size, Span, Spot, Stretch, Style,
};

use super::{OwnFont, TerminalPanel, drawing};

const LINE_HEIGHT: f32 = 1.3;
/// Space between the panel's edges and the text.
pub(super) const PADDING: f32 = 8.;
const BAR: f32 = 2.;
const FAINT: f32 = 0.6;
const FOUND: f32 = 0.35;

pub(super) struct Grid {
    font: Font,
    font_size: Pixels,
    cell_width: Pixels,
    line_height: Pixels,
    /// Where the screen was laid out last, in the window.
    pub(super) bounds: Bounds<Pixels>,
}

impl Grid {
    pub(super) fn measure(window: &Window, cx: &App) -> Self {
        let (family, font_size) = OwnFont::now(cx);
        let font = gpui_kit::font(family);
        let text = window.text_system();
        let id = text.resolve_font(&font);
        let advance = text.advance(id, font_size, 'm');
        let cell_width = advance.map_or(font_size * 0.6, |advance| advance.width);
        Self {
            font,
            font_size,
            cell_width,
            line_height: (font_size * LINE_HEIGHT).round(),
            bounds: Bounds::default(),
        }
    }

    /// Measures again after the font changed in the settings.
    fn follow_font(&mut self, window: &Window, cx: &App) {
        if (self.font.family.clone(), self.font_size) != OwnFont::now(cx) {
            *self = Self {
                bounds: self.bounds,
                ..Self::measure(window, cx)
            };
        }
    }

    /// A cell's width and height, in whole pixels, which some programs ask
    /// the terminal for.
    pub(super) fn cell_pixels(&self) -> (u16, u16) {
        let whole = |pixels: Pixels| u16::try_from(usize::from(pixels)).unwrap_or(u16::MAX);
        (whole(self.cell_width), whole(self.line_height))
    }

    /// The grid that fits in `bounds`.
    fn size_in(&self, bounds: Bounds<Pixels>) -> Size {
        let fits = |room: Pixels, cell: Pixels| {
            let count = usize::from(px((f32::from(room) - PADDING * 2.) / f32::from(cell)));
            u16::try_from(count.max(1)).unwrap_or(u16::MAX)
        };
        let (cell_width, cell_height) = self.cell_pixels();
        Size {
            columns: fits(bounds.size.width, self.cell_width),
            lines: fits(bounds.size.height, self.line_height),
            cell_width,
            cell_height,
        }
    }

    /// The cell under `position`, a point in the window.
    pub(super) fn spot(&self, position: Point<Pixels>) -> Spot {
        let inside = position - self.bounds.origin;
        let x = (f32::from(inside.x) - PADDING).max(0.) / f32::from(self.cell_width);
        let y = (f32::from(inside.y) - PADDING).max(0.) / f32::from(self.line_height);
        Spot {
            line: usize::from(px(y)),
            column: usize::from(px(x)),
            right: x.fract() > 0.5,
        }
    }

    pub(super) fn line_height(&self) -> Pixels {
        self.line_height
    }

    pub(super) fn family(&self) -> SharedString {
        self.font.family.clone()
    }

    pub(super) fn font_size(&self) -> Pixels {
        self.font_size
    }

    pub(super) fn render(
        &mut self,
        shown: Shown,
        window: &Window,
        cx: &Context<TerminalPanel>,
    ) -> AnyElement {
        self.follow_font(window, cx);
        let drawing = Drawing {
            shown,
            palette: Palette::of(cx.theme()),
            font: self.font.clone(),
            font_size: self.font_size,
            cell_width: self.cell_width,
            line_height: self.line_height,
            origin: Point::default(),
        };
        let panel = cx.entity();
        canvas(
            move |bounds, _, cx| laid_out(&panel, bounds, cx),
            move |bounds, (), window, cx| drawing.paint(bounds, window, cx),
        )
        .size_full()
        .into_any_element()
    }
}

/// Fits the shell to the panel as the panel is laid out.
fn laid_out(panel: &Entity<TerminalPanel>, bounds: Bounds<Pixels>, cx: &mut App) {
    panel.update(cx, |panel, _| {
        panel.grid.bounds = bounds;
        let size = panel.grid.size_in(bounds);
        if let super::State::Running(terminal) = &mut panel.state {
            terminal.resize(size);
        }
    });
}

struct Palette {
    ansi: [Hsla; 16],
    foreground: Hsla,
    background: Hsla,
    selection: Hsla,
    found: Hsla,
    cursor: Hsla,
}

impl Palette {
    /// Black and white are xterm's, which themes do not name; light themes
    /// get VS Code's darker whites so white text stays readable.
    fn of(theme: &Theme) -> Self {
        let gray = |value: u8| rgb(value, value, value);
        let (white, bright_white) = if theme.is_dark() {
            (gray(0xe5), gray(0xff))
        } else {
            (gray(0x55), gray(0xa5))
        };
        let ansi = [
            gray(0),
            theme.red,
            theme.green,
            theme.yellow,
            theme.blue,
            theme.magenta,
            theme.cyan,
            white,
            gray(0x66),
            theme.red_light,
            theme.green_light,
            theme.yellow_light,
            theme.blue_light,
            theme.magenta_light,
            theme.cyan_light,
            bright_white,
        ];
        Self {
            ansi,
            foreground: theme.foreground,
            background: theme.background,
            selection: theme.selection,
            found: theme.warning.opacity(FOUND),
            cursor: theme.caret,
        }
    }

    fn color(&self, ink: Ink) -> Hsla {
        match ink {
            Ink::Foreground => self.foreground,
            Ink::Background => self.background,
            Ink::Selection => self.selection,
            Ink::Ansi(index) => self.ansi[usize::from(index % 16)],
            Ink::Rgb(red, green, blue) => rgb(red, green, blue),
        }
    }
}

fn rgb(red: u8, green: u8, blue: u8) -> Hsla {
    let channel = |value: u8| f32::from(value) / 255.;
    Hsla::from(Rgba {
        r: channel(red),
        g: channel(green),
        b: channel(blue),
        a: 1.,
    })
}

/// A count of cells, as a length.
fn cells(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// What is on the screen now.
pub(super) struct Shown {
    pub screen: Screen,
    /// The words looked for.
    pub found: Vec<Stretch>,
    /// What a click would open.
    pub link: Option<Vec<Stretch>>,
    pub focused: bool,
}

struct Drawing {
    shown: Shown,
    palette: Palette,
    font: Font,
    font_size: Pixels,
    cell_width: Pixels,
    line_height: Pixels,
    /// The top left of the first cell, in the window.
    origin: Point<Pixels>,
}

impl Drawing {
    fn paint(mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.origin = bounds.origin + point(px(PADDING), px(PADDING));
        window.with_content_mask(Some(gpui_kit::ContentMask { bounds }), |window| {
            for found in &self.shown.found {
                let place = self.cell(found.line, found.column, found.cells);
                window.paint_quad(fill(place, self.palette.found));
            }
            let lines = self.shown.screen.lines.iter().enumerate();
            let spans = lines.flat_map(|(line, spans)| spans.iter().map(move |span| (line, span)));
            for (line, span) in spans {
                self.paint_span(line, span, window, cx);
            }
            for link in self.shown.link.iter().flatten() {
                let place = self.cell(link.line, link.column, link.cells);
                let under = size(place.size.width, px(1.));
                let at = point(place.origin.x, place.bottom() - px(1.));
                window.paint_quad(fill(Bounds::new(at, under), self.palette.foreground));
            }
            if let Some(cursor) = &self.shown.screen.cursor {
                self.paint_cursor(cursor, window, cx);
            }
        });
    }

    fn cell(&self, line: usize, column: usize, width: usize) -> Bounds<Pixels> {
        let at = point(
            self.origin.x + self.cell_width * cells(column),
            self.origin.y + self.line_height * cells(line),
        );
        Bounds::new(at, size(self.cell_width * cells(width), self.line_height))
    }

    fn paint_span(&self, line: usize, span: &Span, window: &mut Window, cx: &mut App) {
        let place = self.cell(line, span.column, span.cells);
        if span.style.background != Ink::Background {
            window.paint_quad(fill(place, self.palette.color(span.style.background)));
        }
        let color = self.foreground(span);
        let shaped = self.shape(&span.text, &span.style, color, window);
        self.paint_line(&shaped, place.origin, window, cx);
    }

    /// A color the program mixed itself is drawn as it is, and text in the
    /// color of what is under it stays hidden.
    fn foreground(&self, span: &Span) -> Hsla {
        let style = &span.style;
        let mut color = self.palette.color(style.foreground);
        let named = !matches!(style.foreground, Ink::Rgb(..));
        let hidden = style.foreground == style.background;
        if named && !hidden && !drawing::is_drawing(&span.text) {
            let under = self.palette.color(style.background);
            color = vortex_chat::contrast::readable(color, self.palette.background.blend(under));
        }
        if style.faint {
            color.opacity(FAINT)
        } else {
            color
        }
    }

    fn shape(&self, text: &str, style: &Style, color: Hsla, window: &Window) -> ShapedLine {
        let run = self.run(text, style, color);
        let text = SharedString::from(text.to_owned());
        window
            .text_system()
            .shape_line(text, self.font_size, &[run], Some(self.cell_width))
    }

    fn paint_line(
        &self,
        shaped: &ShapedLine,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Err(error) = shaped.paint(at, self.line_height, TextAlign::Left, None, window, cx) {
            log::warn!("cannot draw the terminal's text: {error:#}");
        }
    }

    fn run(&self, text: &str, style: &Style, color: Hsla) -> TextRun {
        let mut font = self.font.clone();
        if style.bold {
            font = font.bold();
        }
        if style.italic {
            font = font.italic();
        }
        let line = Some(color);
        TextRun {
            len: text.len(),
            font,
            color,
            background_color: None,
            underline: (style.decoration == Decoration::Underline).then_some(UnderlineStyle {
                thickness: px(1.),
                color: line,
                wavy: false,
            }),
            strikethrough: (style.decoration == Decoration::Strikethrough).then_some(
                StrikethroughStyle {
                    thickness: px(1.),
                    color: line,
                },
            ),
        }
    }

    /// A block shows the character under it in the background's color; it
    /// is hollow while the keyboard is elsewhere.
    fn paint_cursor(&self, cursor: &Cursor, window: &mut Window, cx: &mut App) {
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
