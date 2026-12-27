use gpui_kit::{
    App, SharedString, Window,
    base::{ReduceMotionPreference, set_reduce_motion_preference},
    component::{Theme, ThemeMode, ThemeRegistry},
    px,
};
use vortex_chat::{Brand, contrast::readable};
use vortex_settings::{Motion, Settings, ThemeMode as ModeSetting};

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
    settle(cx);
    let motion = match settings.ui.motion {
        Motion::System => ReduceMotionPreference::System,
        Motion::Reduced => ReduceMotionPreference::Reduce,
        Motion::Full => ReduceMotionPreference::Allow,
    };
    set_reduce_motion_preference(motion, cx);
    Theme::update(cx, |theme| {
        theme.font_size = px((settings.ui.font_size + zoom).max(6.0));
        theme.font_family = font_or_default(&settings.ui.font_family, &defaults.ui);
        theme.mono_font_size = px(settings.editor.font_size);
        theme.mono_font_family = font_or_default(&settings.editor.font_family, &defaults.mono);
    });
    diagnostics
}

/// Takes on the system's light or dark look, which the system changed.
pub fn follow_system(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
    settle(cx);
}

/// What goes over a theme just loaded.
fn settle(cx: &mut App) {
    apply_brand(cx);
    Theme::update(cx, keep_readable);
}

/// Brings what the theme draws its main buttons and warnings in to where it
/// can be read: themes made for other editors do not all hold to that.
fn keep_readable(theme: &mut Theme) {
    // A warning is also read in panels and on buttons under the pointer.
    let papers = [
        theme.background,
        theme.title_bar,
        theme.popover,
        theme.accent,
        theme.secondary_active,
    ];
    let page = theme.background;
    let colors = &mut theme.colors;
    colors.warning = papers.into_iter().fold(colors.warning, |color, paper| {
        readable(color, page.blend(paper))
    });
    for (text, papers) in [
        (
            colors.primary_foreground,
            [
                &mut colors.primary,
                &mut colors.primary_hover,
                &mut colors.primary_active,
            ],
        ),
        (
            colors.button_primary_foreground,
            [
                &mut colors.button_primary,
                &mut colors.button_primary_hover,
                &mut colors.button_primary_active,
            ],
        ),
    ] {
        for paper in papers {
            *paper = readable(page.blend(*paper), text);
        }
    }
}

/// Puts the harness's color over the theme's own, which is Claude's. Codex's
/// look is monochrome, which Vortex's own graphite shares.
fn apply_brand(cx: &mut App) {
    let brand = cx.try_global::<Brand>().copied().unwrap_or_default();
    if brand == Brand::Claude {
        return;
    }
    let (color, on_it) = (brand.own_color(cx), brand.own_foreground(cx));
    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        colors.primary = color;
        colors.primary_hover = color.opacity(0.85);
        colors.primary_active = color.opacity(0.7);
        colors.primary_foreground = on_it;
        colors.button_primary = colors.primary;
        colors.button_primary_hover = colors.primary_hover;
        colors.button_primary_active = colors.primary_active;
        colors.button_primary_foreground = on_it;
        colors.ring = color.opacity(0.6);
        colors.sidebar_primary = color;
        colors.sidebar_primary_foreground = on_it;
        colors.link = color;
        colors.selection = color.opacity(0.2);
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
    use vortex_chat::contrast::{LEAST, contrast};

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

    #[gpui_kit::test]
    fn main_buttons_and_warnings_can_be_read_in_every_theme(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            register_themes(cx);
            let themes = ThemeRegistry::global(cx).sorted_themes();
            let themes: Vec<_> = themes.into_iter().cloned().collect();
            let brands = Brand::HARNESSES.map(|(brand, _)| brand);
            for config in themes {
                for brand in brands.into_iter().chain([Brand::Vortex]) {
                    cx.set_global(brand);
                    Theme::update(cx, |theme| theme.apply_config(&config));
                    settle(cx);
                    let theme = Theme::global(cx);
                    let on = theme.button_primary_foreground;
                    for (what, text, paper) in [
                        ("a button", on, theme.button_primary),
                        ("one under the pointer", on, theme.button_primary_hover),
                        ("one held", on, theme.button_primary_active),
                        ("a mark", theme.primary_foreground, theme.primary),
                        ("a warning", theme.warning, theme.background),
                        ("one on a button", theme.warning, theme.accent),
                    ] {
                        // The way there is halved a few times, not solved.
                        let measured = contrast(text, theme.background.blend(paper));
                        let name = &config.name;
                        assert!(
                            measured >= LEAST - 0.05,
                            "{what} in {name}, {brand:?}: {measured}"
                        );
                    }
                }
            }
        });
    }
}
