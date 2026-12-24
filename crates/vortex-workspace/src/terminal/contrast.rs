//! Keeps the terminal's text readable on what it is drawn on: a program
//! names a color by its number and cannot know the theme's.

use gpui_kit::{Hsla, Rgba};

/// WCAG's least for body text, which VS Code's terminal holds to as well.
const LEAST: f32 = 4.5;
/// Halvings of the way to black or white: past these the eye sees no
/// difference.
const STEPS: usize = 7;

/// `color`, or the nearest to it on the way to black or white that can be
/// read on `background`, an opaque color.
pub(super) fn readable(color: Hsla, background: Hsla) -> Hsla {
    let (ink, paper) = (color.to_rgb(), background.to_rgb());
    if contrast(ink, paper) >= LEAST {
        return color;
    }
    let pole = |value| Rgba {
        r: value,
        g: value,
        b: value,
        a: ink.a,
    };
    let (black, white) = (pole(0.), pole(1.));
    let end = if contrast(black, paper) > contrast(white, paper) {
        black
    } else {
        white
    };
    let (mut unreadable, mut enough) = (0., 1.);
    for _ in 0..STEPS {
        let half = f32::midpoint(unreadable, enough);
        if contrast(mix(ink, end, half), paper) >= LEAST {
            enough = half;
        } else {
            unreadable = half;
        }
    }
    mix(ink, end, enough).into()
}

/// Whether `text` only draws, as progress bars and prompts' arrows do:
/// their pieces are to match the cells beside them.
pub(super) fn is_drawing(text: &str) -> bool {
    let drawing = |c: char| matches!(c, '\u{2500}'..='\u{259f}' | '\u{e0a0}'..='\u{e0d7}');
    text.chars().all(|c| c == ' ' || drawing(c))
}

fn mix(from: Rgba, to: Rgba, part: f32) -> Rgba {
    let channel = |from: f32, to: f32| from + (to - from) * part;
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: from.a,
    }
}

/// WCAG's contrast of two colors.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn luminance(color: Rgba) -> f32 {
    let linear = |value: f32| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(value: f32) -> Hsla {
        gpui_kit::hsla(0., 0., value, 1.)
    }

    #[test]
    fn faint_text_is_brought_to_where_it_can_be_read() {
        let alarm = gpui_kit::hsla(0., 0.7, 0.5, 1.);
        let yellow = gpui_kit::hsla(0.15, 0.9, 0.6, 1.);
        for (ink, paper) in [
            (gray(0.33), alarm),
            (yellow, gray(1.)),
            (gray(0.4), gray(0.1)),
        ] {
            let read = readable(ink, paper);
            let measured = contrast(read.to_rgb(), paper.to_rgb());
            assert!(measured >= LEAST - 0.05, "{measured}");
            assert!(measured < 6., "no further than needed: {measured}");
        }
        assert_eq!(readable(gray(0.), gray(1.)), gray(0.), "as it was");
    }

    #[test]
    fn bars_and_arrows_only_draw() {
        assert!(is_drawing("██▌  "));
        assert!(!is_drawing("█ 40%"));
    }
}
