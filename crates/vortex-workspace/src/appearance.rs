use gpui_kit::{
    App, SharedString,
    component::{Theme, ThemeMode, ThemeRegistry},
    px,
};
use vortex_chat::Brand;
use vortex_settings::{Settings, ThemeMode as ModeSetting};

/// Vortex's own look, and a few of the looks people love in other editors,
/// four dark and four light, to choose from in the settings.
const BUNDLED_THEMES: [&str; 2] = [
    include_str!("../../../assets/themes/vortex.json"),
    include_str!("../../../assets/themes/popular.json"),
];
const FALLBACK_LIGHT: &str = "Vortex Light";
const FALLBACK_DARK: &str = "Vortex Dark";

pub fn register_themes(cx: &mut App) {
    for themes in BUNDLED_THEMES {
        if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(themes) {
            log::error!("bundled themes failed to load: {error:#}");
        }
    }
}

/// Fonts that gpui-kit picked for this platform, restored when a font setting
/// is cleared.
#[derive(Clone)]
pub struct DefaultFonts {
    ui: SharedString,
    mono: SharedString,
}

impl DefaultFonts {
    pub fn capture(cx: &App) -> Self {
        let theme = Theme::global(cx);
        Self {
            ui: theme.font_family.clone(),
            mono: theme.mono_font_family.clone(),
        }
    }
}

/// Applies theme and font settings. `zoom` is a session-only offset on the UI
/// font size. Returns problems to show the user.
pub fn apply(settings: &Settings, zoom: f32, defaults: &DefaultFonts, cx: &mut App) -> Vec<String> {
    let mut diagnostics = Vec::new();
    let light = resolve_theme(&settings.theme.light, FALLBACK_LIGHT, &mut diagnostics, cx);
    let dark = resolve_theme(&settings.theme.dark, FALLBACK_DARK, &mut diagnostics, cx);

    Theme::update(cx, |theme| {
        if let Some(light) = light {
            theme.light_theme = light;
        }
        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
    });
    match settings.theme.mode {
        ModeSetting::System => Theme::sync_system_appearance(None, cx),
        ModeSetting::Light => Theme::change(ThemeMode::Light, None, cx),
        ModeSetting::Dark => Theme::change(ThemeMode::Dark, None, cx),
    }
    apply_brand(cx);
    Theme::update(cx, |theme| {
        theme.font_size = px((settings.ui.font_size + zoom).max(6.0));
        theme.font_family = font_or_default(&settings.ui.font_family, &defaults.ui);
        theme.mono_font_size = px(settings.editor.font_size);
        theme.mono_font_family = font_or_default(&settings.editor.font_family, &defaults.mono);
    });
    diagnostics
}

/// Puts Codex's monochrome look, which Vortex's own graphite shares, over
/// the theme's brand color; Claude's is the theme's own.
fn apply_brand(cx: &mut App) {
    if cx.try_global::<Brand>().copied().unwrap_or_default() == Brand::Claude {
        return;
    }
    // Codex's look is monochrome: the accent is the theme's own text color,
    // white in a dark theme and near black in a light one.
    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        let (text, page) = (colors.foreground, colors.background);
        colors.primary = text;
        colors.primary_hover = text.opacity(0.85);
        colors.primary_active = text.opacity(0.7);
        colors.primary_foreground = page;
        colors.button_primary_foreground = page;
        colors.ring = text.opacity(0.6);
        colors.sidebar_primary = text;
        colors.sidebar_primary_foreground = page;
        colors.link = text;
        colors.selection = text.opacity(0.2);
    });
}

fn resolve_theme(
    name: &str,
    fallback: &str,
    diagnostics: &mut Vec<String>,
    cx: &App,
) -> Option<std::rc::Rc<gpui_kit::component::ThemeConfig>> {
    let themes = ThemeRegistry::global(cx).themes();
    // Vortex's own themes were called Kiln's before, as settings may still
    // name them.
    let renamed = name
        .strip_prefix("Kiln ")
        .map(|rest| format!("Vortex {rest}"));
    if let Some(theme) = themes.get(renamed.as_deref().unwrap_or(name)) {
        return Some(theme.clone());
    }
    diagnostics.push(format!("theme `{name}` not found, using `{fallback}`"));
    themes.get(fallback).cloned()
}

/// The themes for `mode`, by name.
pub fn theme_names(mode: ThemeMode, cx: &App) -> Vec<String> {
    let themes = ThemeRegistry::global(cx).sorted_themes().into_iter();
    let fitting = themes.filter(|theme| theme.mode == mode);
    fitting.map(|theme| theme.name.to_string()).collect()
}

fn font_or_default(setting: &str, default: &SharedString) -> SharedString {
    if setting.trim().is_empty() {
        default.clone()
    } else {
        SharedString::from(setting.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn four_dark_and_four_light_themes_come_with_vortex_and_load(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            register_themes(cx);
            let themes = ThemeRegistry::global(cx).sorted_themes();
            let named = |mode| -> Vec<String> {
                themes
                    .iter()
                    .filter(|theme| theme.mode == mode)
                    .map(|theme| theme.name.to_string())
                    .collect()
            };
            let dark = named(ThemeMode::Dark);
            let light = named(ThemeMode::Light);
            for name in [
                "Vortex Dark",
                "Dracula",
                "One Dark",
                "Tokyo Night",
                "Catppuccin Mocha",
            ] {
                assert!(dark.iter().any(|have| have == name), "{name} in {dark:?}");
            }
            for name in [
                "Vortex Light",
                "GitHub Light",
                "Solarized Light",
                "Catppuccin Latte",
                "One Light",
            ] {
                assert!(light.iter().any(|have| have == name), "{name} in {light:?}");
            }
        });
    }

    /// WCAG's contrast of two opaque colors.
    fn contrast(a: gpui_kit::Hsla, b: gpui_kit::Hsla) -> f32 {
        let luminance = |color: gpui_kit::Hsla| {
            let rgb = color.to_rgb();
            let linear = |c: f32| ((c + 0.055) / 1.055).powf(2.4);
            0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[gpui_kit::test]
    fn what_is_selected_stands_out_in_every_theme(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            register_themes(cx);
            let themes = ThemeRegistry::global(cx).sorted_themes();
            let themes: Vec<_> = themes.into_iter().cloned().collect();
            for config in themes {
                if config.is_default {
                    continue;
                }
                gpui_kit::component::Theme::global_mut(cx).apply_config(&config);
                let theme = gpui_kit::component::Theme::global(cx);
                let on_page = |color| contrast(theme.background.blend(color), theme.background);
                let selection = on_page(theme.selection);
                assert!(selection >= 1.4, "text in {}: {selection}", config.name);
                let (row, hover) = (on_page(theme.list_active), on_page(theme.list_hover));
                assert!(row > hover, "a row in {}: {row}, {hover}", config.name);
            }
        });
    }

    #[gpui_kit::test]
    fn table_headings_stand_out_from_their_background(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            register_themes(cx);
            for name in [FALLBACK_DARK, FALLBACK_LIGHT] {
                let themes = ThemeRegistry::global(cx).themes();
                let config = themes.get(name).cloned().expect("built in");
                gpui_kit::component::Theme::global_mut(cx).apply_config(&config);
                let theme = gpui_kit::component::Theme::global(cx);
                let measured = contrast(theme.table_head_foreground, theme.background);
                assert!(measured >= 4.5, "{name}: {measured}");
            }
        });
    }
}
