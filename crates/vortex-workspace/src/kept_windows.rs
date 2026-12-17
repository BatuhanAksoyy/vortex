//! The windows Vortex had open and where each was, so the next start opens
//! them all again. A window's chats are in the layout file, under its key.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use gpui_kit::{App, Bounds, Pixels, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

/// The key of the window there was before Vortex kept several.
pub const FIRST: &str = "window";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Windowed,
    Maximized,
    Fullscreen,
}

/// Where a window was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Left, top, width and height, on its display; for a maximized or
    /// fullscreen window, what it goes back to.
    bounds: [f32; 4],
    state: State,
    /// The display's id that outlives a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    display: Option<String>,
}

impl Place {
    pub fn of(window: &Window, cx: &App) -> Self {
        let (state, bounds) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (State::Windowed, bounds),
            WindowBounds::Maximized(bounds) => (State::Maximized, bounds),
            WindowBounds::Fullscreen(bounds) => (State::Fullscreen, bounds),
        };
        let display = window.display(cx).and_then(|display| display.uuid().ok());
        Self {
            bounds: [
                bounds.origin.x,
                bounds.origin.y,
                bounds.size.width,
                bounds.size.height,
            ]
            .map(f32::from),
            state,
            display: display.map(|uuid| uuid.to_string()),
        }
    }

    pub fn bounds(&self) -> WindowBounds {
        let [left, top, width, height] = self.bounds.map(px);
        let bounds: Bounds<Pixels> = Bounds::new(point(left, top), size(width, height));
        match self.state {
            State::Windowed => WindowBounds::Windowed(bounds),
            State::Maximized => WindowBounds::Maximized(bounds),
            State::Fullscreen => WindowBounds::Fullscreen(bounds),
        }
    }

    pub fn display(&self) -> Option<&str> {
        self.display.as_deref()
    }
}

#[derive(Clone, Debug)]
pub struct KeptWindows {
    path: PathBuf,
}

impl KeptWindows {
    /// The file beside the layout file at `layouts`.
    pub fn beside(layouts: &Path) -> Self {
        Self {
            path: layouts.with_file_name("windows.json"),
        }
    }

    /// The windows to open, by key; a missing or damaged file keeps none.
    pub fn load(&self) -> BTreeMap<String, Place> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// A key no kept window has.
    pub fn unused_key(&self) -> String {
        let kept = self.load();
        let mut numbered = (2_u32..).map(|number| format!("{FIRST}-{number}"));
        numbered
            .find(|key| !kept.contains_key(key))
            .unwrap_or_default()
    }

    pub fn keep(&self, key: &str, place: Place) -> anyhow::Result<()> {
        let mut windows = self.load();
        if windows.get(key) == Some(&place) {
            return Ok(());
        }
        windows.insert(key.to_owned(), place);
        self.write(&windows)
    }

    pub fn forget(&self, key: &str) -> anyhow::Result<()> {
        let mut windows = self.load();
        if windows.remove(key).is_none() {
            return Ok(());
        }
        self.write(&windows)
    }

    fn write(&self, windows: &BTreeMap<String, Place>) -> anyhow::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        // Renamed over the file, so a crash mid-write leaves the previous one.
        let temporary = self.path.with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_string_pretty(windows)?)
            .with_context(|| format!("cannot write {}", temporary.display()))?;
        std::fs::rename(&temporary, &self.path)
            .with_context(|| format!("cannot write {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_are_kept_by_key_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let file = KeptWindows::beside(&dir.path().join("layouts.json"));
        assert!(file.load().is_empty());
        assert_eq!(file.unused_key(), "window-2");
        let place = Place {
            bounds: [10., 20., 800., 600.],
            state: State::Fullscreen,
            display: None,
        };
        file.keep(FIRST, place.clone()).unwrap();
        file.keep("window-2", place.clone()).unwrap();
        assert_eq!(file.unused_key(), "window-3");
        assert_eq!(file.load().get("window-2"), Some(&place));
        assert!(matches!(place.bounds(), WindowBounds::Fullscreen(_)));
        file.forget("window-2").unwrap();
        assert_eq!(file.load().into_keys().collect::<Vec<_>>(), [FIRST]);
    }
}
