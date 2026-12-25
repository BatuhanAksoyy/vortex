//! The font of the terminals: the editor's, but for what the settings and
//! zooming in a terminal say.

use gpui_kit::{App, Global, Pixels, SharedString, component::ActiveTheme as _, px};
use vortex_settings::TerminalSettings;

const SMALLEST: f32 = 6.;

#[derive(Clone, Default)]
pub struct OwnFont {
    /// Empty for the editor's.
    family: SharedString,
    /// 0 for the editor's.
    size: f32,
    /// What zooming in a terminal adds, until Vortex closes.
    zoom: f32,
}

impl Global for OwnFont {}

impl OwnFont {
    pub fn follow(settings: &TerminalSettings, cx: &mut App) {
        let own = cx.default_global::<Self>();
        own.family = settings.font_family.clone().into();
        own.size = settings.font_size;
    }

    /// Adds `by` to the size; `None` takes all that was added away.
    pub fn zoom(by: Option<f32>, cx: &mut App) {
        let (_, size) = Self::now(cx);
        let own = cx.default_global::<Self>();
        own.zoom = match by {
            Some(by) if f32::from(size) + by >= SMALLEST => own.zoom + by,
            Some(_) => own.zoom,
            None => 0.,
        };
        cx.refresh_windows();
    }

    pub(super) fn now(cx: &App) -> (SharedString, Pixels) {
        let theme = cx.theme();
        let own = cx.try_global::<Self>().cloned().unwrap_or_default();
        let family = if own.family.is_empty() {
            theme.mono_font_family.clone()
        } else {
            own.family
        };
        let size = if own.size > 0. {
            px(own.size)
        } else {
            theme.mono_font_size
        };
        (family, (size + px(own.zoom)).max(px(SMALLEST)))
    }
}
