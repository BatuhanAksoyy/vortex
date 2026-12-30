//! Vortex's theme, as the phone paints with it.

use gpui_kit::{
    App, Hsla, Rgba,
    component::{ActiveTheme as _, Theme, ThemeColor},
};
use vortex_remote::{Look, Palette, ThemeChoice, ToPhone};

/// `color` as `#rrggbb`, which is all the phone accepts.
fn hex(color: Hsla) -> String {
    let rgba = Rgba::from(color);
    let text = serde_json::to_value(rgba)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    text.chars().take(7).collect()
}

fn palette(colors: &ThemeColor) -> Palette {
    Palette {
        background: hex(colors.background),
        surface: hex(colors.sidebar),
        text: hex(colors.foreground),
        muted: hex(colors.muted_foreground),
        border: hex(colors.border),
        accent: hex(colors.primary),
        on_accent: hex(colors.primary_foreground),
        danger: hex(colors.danger),
        success: hex(colors.success),
        fill: hex(colors.muted),
        field: hex(colors.input),
    }
}

/// Every theme Vortex has, for the phone to pick its own from.
pub(super) fn all(cx: &App) -> ToPhone {
    let themes = gpui_kit::component::ThemeRegistry::global(cx).sorted_themes();
    let themes = themes
        .into_iter()
        .map(|config| {
            let mut theme: Theme = Theme::global(cx).clone();
            theme.apply_config(config);
            ThemeChoice {
                name: config.name.to_string(),
                look: if config.mode.is_dark() {
                    Look::Dark
                } else {
                    Look::Light
                },
                palette: palette(&theme.colors),
            }
        })
        .collect();
    ToPhone::Themes { themes }
}

/// The theme the user chose for each look, whichever one is shown now.
pub(super) fn current(cx: &App) -> ToPhone {
    let theme = cx.theme();
    let look = |config: &std::rc::Rc<gpui_kit::component::ThemeConfig>| {
        let mut other: Theme = Theme::global(cx).clone();
        other.apply_config(config);
        palette(&other.colors)
    };
    ToPhone::Theme {
        name: theme.theme_name().to_string(),
        light: Box::new(look(&theme.light_theme)),
        dark: Box::new(look(&theme.dark_theme)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone refuses a whole theme over one value that is not `#rrggbb`,
    /// and reads these key names.
    #[gpui_kit::test]
    fn the_theme_message_has_the_shape_the_phone_reads(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let message = cx.update(|cx| current(cx));
        let json = serde_json::to_value(&message).unwrap();
        assert_eq!(json["type"], "theme");
        for look in ["light", "dark"] {
            let palette = json[look].as_object().expect("a palette");
            let names = [
                "background",
                "surface",
                "text",
                "muted",
                "border",
                "accent",
                "on_accent",
                "danger",
                "success",
                // Optional on the phone, sent by this Vortex.
                "fill",
                "field",
            ];
            assert_eq!(palette.len(), names.len());
            for name in names {
                let value = palette[name].as_str().unwrap_or_default();
                let hex = value.strip_prefix('#').unwrap_or_default();
                assert!(
                    hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()),
                    "{look}.{name} = {value:?}"
                );
            }
        }
        let hello = ToPhone::Hello {
            protocol: vortex_remote::PROTOCOL,
            vortex: "1.4.0".into(),
            receipts: true,
        };
        let hello = serde_json::to_value(hello).unwrap();
        assert_eq!(
            hello,
            serde_json::json!({ "type": "hello", "protocol": 1, "vortex": "1.4.0", "receipts": true })
        );
    }

    #[test]
    fn a_color_is_six_hex_digits() {
        let text = hex(gpui_kit::hsla(0., 0., 1., 1.));
        assert_eq!(text, "#ffffff");
        assert!(text.starts_with('#') && text.len() == 7);
    }

    #[gpui_kit::test]
    fn every_theme_vortex_has_is_offered_as_one_look_of_hex_colors(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::appearance::register_themes(cx);
        });
        let message = cx.update(|cx| all(cx));
        let ToPhone::Themes { themes } = message else {
            panic!("not the themes");
        };
        let look = |name: &str| {
            themes
                .iter()
                .find(|theme| theme.name == name)
                .map(|t| t.look)
        };
        assert_eq!(look("Dracula"), Some(Look::Dark));
        assert_eq!(look("One Light"), Some(Look::Light));
        for theme in &themes {
            let json = serde_json::to_value(&theme.palette).unwrap();
            for (name, value) in json.as_object().expect("a palette") {
                let hex = value
                    .as_str()
                    .unwrap_or_default()
                    .strip_prefix('#')
                    .unwrap_or_default();
                assert!(
                    hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()),
                    "{}.{name} = {value}",
                    theme.name
                );
            }
        }
    }
}
