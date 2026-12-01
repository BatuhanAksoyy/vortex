//! The pairing's QR code, drawn as squares.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Hsla, TestSupportExt, black,
    component::{h_flex, v_flex},
    div, px, white,
};
use qrcode::{Color, QrCode};

/// How big a module of the code is drawn.
const MODULE: f32 = 4.;
/// Blank modules round the code, which scanners need.
const QUIET: usize = 3;

/// The code for `link`, black on white whatever the theme, as scanners need.
pub(super) fn code(link: &str) -> AnyElement {
    let Ok(qr) = QrCode::new(link.as_bytes()) else {
        return div()
            .child("The pairing is too long to draw.")
            .into_any_element();
    };
    let width = qr.width();
    let colors = qr.to_colors();
    let at = |x: usize, y: usize| -> Hsla {
        let inside = x >= QUIET && y >= QUIET && x < width + QUIET && y < width + QUIET;
        let dark = inside && colors[(y - QUIET) * width + (x - QUIET)] == Color::Dark;
        if dark { black() } else { white() }
    };
    let side = width + 2 * QUIET;
    v_flex()
        .id("pairing-code")
        .test_support()
        .aria_label("QR code for pairing")
        .children((0..side).map(|y| {
            h_flex()
                .children((0..side).map(|x| div().size(px(MODULE)).bg(at(x, y)).into_any_element()))
        }))
        .into_any_element()
}
