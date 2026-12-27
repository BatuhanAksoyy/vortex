//! Colors that can be read on each other, whatever theme, harness color or
//! terminal program chose them.

use gpui_kit::{Hsla, Rgba, rgb};

/// WCAG's least for body text, which VS Code's terminal holds to as well.
pub const LEAST: f32 = 4.5;
/// Halvings of the way to black or white: past these the eye sees no
/// difference.
const STEPS: usize = 7;

/// `color`, or the nearest to it on the way to black or white that can be
/// read on `background`, an opaque color.
#[must_use]
pub fn readable(color: Hsla, background: Hsla) -> Hsla {
    let (ink, paper) = (color.to_rgb(), background.to_rgb());
    if ratio(ink, paper) >= LEAST {
        return color;
    }
    let pole = |value| Rgba {
        r: value,
        g: value,
        b: value,
        a: ink.a,
    };
    let (black, white) = (pole(0.), pole(1.));
    let end = if ratio(black, paper) > ratio(white, paper) {
        black
    } else {
        white
    };
    let (mut unreadable, mut enough) = (0., 1.);
    for _ in 0..STEPS {
        let half = f32::midpoint(unreadable, enough);
        if ratio(mix(ink, end, half), paper) >= LEAST {
            enough = half;
        } else {
            unreadable = half;
        }
    }
    mix(ink, end, enough).into()
}

/// What is written on `background`: `usual` where it can be read, else near
/// black or white.
#[must_use]
pub fn text_on(background: Hsla, usual: Hsla) -> Hsla {
    if contrast(usual, background) >= LEAST {
        return usual;
    }
    let (dark, light): (Hsla, Hsla) = (rgb(0x1f_1f_1f).into(), gpui_kit::white());
    if contrast(dark, background) > contrast(light, background) {
        dark
    } else {
        light
    }
}

/// WCAG's contrast of two opaque colors.
#[must_use]
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    ratio(a.to_rgb(), b.to_rgb())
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

fn ratio(a: Rgba, b: Rgba) -> f32 {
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
            let measured = contrast(read, paper);
            assert!(measured >= LEAST - 0.05, "{measured}");
            assert!(measured < 6., "no further than needed: {measured}");
        }
        assert_eq!(readable(gray(0.), gray(1.)), gray(0.), "as it was");
    }

    #[test]
    fn text_on_a_color_is_its_own_while_it_can_be_read() {
        let (blue, orange) = (
            gpui_kit::hsla(0.62, 0.7, 0.5, 1.),
            gpui_kit::hsla(0.045, 0.63, 0.6, 1.),
        );
        assert_eq!(text_on(blue, gray(1.)), gray(1.));
        let dark = text_on(orange, gray(1.));
        assert!(dark.l < 0.2, "{dark:?}");
        assert!(contrast(dark, orange) >= LEAST);
    }
}
