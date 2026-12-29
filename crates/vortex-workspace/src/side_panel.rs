//! What the panels beside the chats show, which of their parts are put
//! away, and how wide they and the activity bar are, kept across restarts.

use std::path::Path;

use anyhow::Context as _;
use gpui_kit::{App, Entity, Window, component::resizable::ResizableState};
use serde::{Deserialize, Serialize};

pub const DEFAULT_BAR: f32 = 48.;
const MIN_BAR: f32 = 40.;
pub const MAX_BAR: f32 = 96.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    #[default]
    Files,
    Git,
    Search,
}

/// The panels beside or under the chats; each opens and closes on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
    Browser,
    Terminal,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidePanel {
    /// The activity bar's width, in pixels at the default zoom.
    bar_width: f32,
    /// The panel's width with a file or a diff beside its list, in pixels;
    /// `None` until the user sizes it.
    pub page_width: Option<f32>,
    /// The same with the list alone.
    pub list_width: Option<f32>,
    pub page: Page,
    pub open: bool,
    /// Which of the panels beside or under the chats are open.
    open_asides: OpenAsides,
    /// The width of the panels on the chats' left and right, and the height
    /// of those under them, in pixels; `None` until the user sizes them.
    /// Kept by place, so a browser and a terminal in different places each
    /// keep theirs.
    pub aside_left: Option<f32>,
    pub aside_right: Option<f32>,
    pub aside_bottom: Option<f32>,
    pub put_away: PutAway,
    pub splits: Splits,
}

/// A divider inside one of the panel's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// Between the tree and the editor.
    Tree,
    /// Between the results of a search and the editor.
    Results,
    /// Between the changes and the diff.
    Changes,
    /// Between the changes and the history under them.
    History,
}

/// How large the part before each divider is, in pixels; `None` until the
/// user moves it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Splits {
    tree: Option<f32>,
    results: Option<f32>,
    changes: Option<f32>,
    history: Option<f32>,
}

impl Splits {
    pub fn get(&self, split: Split) -> Option<f32> {
        match split {
            Split::Tree => self.tree,
            Split::Results => self.results,
            Split::Changes => self.changes,
            Split::History => self.history,
        }
    }

    pub fn set(&mut self, split: Split, size: f32) {
        let kept = match split {
            Split::Tree => &mut self.tree,
            Split::Results => &mut self.results,
            Split::Changes => &mut self.changes,
            Split::History => &mut self.history,
        };
        *kept = Some(size);
    }
}

/// The user moved a divider.
pub struct SplitMoved(pub Split, pub f32);

/// Which panels are open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct OpenAsides {
    browser: bool,
    terminal: bool,
}

/// The parts of the pages the user put away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PutAway {
    /// The Files page's tree, leaving the editor.
    pub tree: bool,
    /// The Search page's boxes and results, leaving the editor.
    pub results: bool,
    #[serde(flatten)]
    git: GitAway,
}

/// Which side of the Git page the user put away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct GitAway {
    /// The Git page's changes and history, leaving the diff.
    git_list: bool,
    /// The Git page's diff, leaving the changes and history.
    git_diff: bool,
}

impl Default for SidePanel {
    fn default() -> Self {
        Self {
            bar_width: DEFAULT_BAR,
            page_width: None,
            list_width: None,
            page: Page::default(),
            open: false,
            open_asides: OpenAsides::default(),
            aside_left: None,
            aside_right: None,
            aside_bottom: None,
            put_away: PutAway::default(),
            splits: Splits::default(),
        }
    }
}

impl PutAway {
    /// The same with both sides of the Git page shown.
    #[must_use]
    pub fn with_git_shown(self) -> Self {
        Self {
            git: GitAway::default(),
            ..self
        }
    }

    /// Whether the Git page's list and its diff are put away. Never both,
    /// or the page would be empty, even from a file edited by hand.
    pub fn git(self) -> (bool, bool) {
        (self.git.git_list, self.git.git_diff && !self.git.git_list)
    }

    /// Puts the Git page's list away, or shows it again; the diff comes back
    /// if it was away too.
    pub fn toggle_git_list(&mut self) {
        let (list, diff) = self.git();
        self.git.git_list = !list;
        self.git.git_diff = diff && list;
    }

    /// Puts the Git page's diff away, or shows it again; the list comes back
    /// if it was away too.
    pub fn toggle_git_diff(&mut self) {
        let (list, diff) = self.git();
        self.git.git_diff = !diff;
        self.git.git_list = list && diff;
    }
}

impl SidePanel {
    #[must_use]
    pub fn is_open(self, aside: Aside) -> bool {
        match aside {
            Aside::Browser => self.open_asides.browser,
            Aside::Terminal => self.open_asides.terminal,
        }
    }

    pub fn set_open(&mut self, aside: Aside, open: bool) {
        match aside {
            Aside::Browser => self.open_asides.browser = open,
            Aside::Terminal => self.open_asides.terminal = open,
        }
    }

    /// Keeps the panel's width with a file or a diff beside its list, or
    /// with the list alone.
    pub fn set_width(&mut self, wide: bool, width: Option<f32>) {
        let kept = if wide {
            &mut self.page_width
        } else {
            &mut self.list_width
        };
        *kept = width;
    }

    pub fn bar_width(self) -> f32 {
        self.bar_width.clamp(MIN_BAR, MAX_BAR)
    }

    pub fn set_bar_width(&mut self, width: f32) {
        self.bar_width = width.clamp(MIN_BAR, MAX_BAR);
    }

    /// What was kept in the file at `path`; a missing or damaged one keeps
    /// the defaults.
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).ok();
        let kept = text.and_then(|text| serde_json::from_str(&text).ok());
        kept.unwrap_or_default()
    }

    /// Tells `page` of a divider the user moved, by the size of the part
    /// at `at` of those it divides.
    pub fn follow_split<P: gpui_kit::EventEmitter<SplitMoved>>(
        split: Split,
        at: usize,
        page: &gpui_kit::Context<P>,
    ) -> impl Fn(&Entity<ResizableState>, &mut Window, &mut App) + 'static + use<P> {
        let page = page.weak_entity();
        move |state, _, cx| {
            let size = state.read(cx).sizes().get(at).copied().map(f32::from);
            if let Some(size) = size {
                let _ = page.update(cx, |_, cx| cx.emit(SplitMoved(split, size)));
            }
        }
    }

    pub fn save(self, path: &Path) -> anyhow::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("cannot create {}", folder.display()))?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&self)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_kept_and_stays_within_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data/side-panel.json");
        assert_eq!(SidePanel::load(&path), SidePanel::default());
        let mut panel = SidePanel::default();
        panel.set_bar_width(64.);
        panel.page = Page::Git;
        panel.page_width = Some(700.);
        panel.open = true;
        panel.set_open(Aside::Terminal, true);
        panel.aside_right = Some(420.);
        panel.splits.set(Split::Tree, 300.);
        assert_eq!(panel.splits.get(Split::Tree), Some(300.));
        panel.put_away.toggle_git_diff();
        panel.save(&path).unwrap();
        assert_eq!(SidePanel::load(&path), panel);
        panel.set_bar_width(1000.);
        assert!((panel.bar_width() - MAX_BAR).abs() < 0.1);
        std::fs::write(&path, "{").unwrap();
        assert_eq!(SidePanel::load(&path), SidePanel::default());
    }

    #[test]
    fn each_panel_opens_on_its_own_and_an_old_file_loads_closed() {
        let mut panel = SidePanel::default();
        panel.set_open(Aside::Browser, true);
        assert!(panel.is_open(Aside::Browser) && !panel.is_open(Aside::Terminal));
        panel.set_open(Aside::Terminal, true);
        assert!(panel.is_open(Aside::Browser), "the browser stays");
        let old = r#"{ "aside": "terminal", "browser_width": 500.0, "page_width": 300.0 }"#;
        let loaded: SidePanel = serde_json::from_str(old).unwrap();
        assert!(!loaded.is_open(Aside::Browser) && !loaded.is_open(Aside::Terminal));
        assert_eq!(loaded.page_width, Some(300.));
        assert_eq!(loaded.list_width, None);
    }

    #[test]
    fn the_git_page_keeps_one_side_shown() {
        let mut away = PutAway::default();
        away.toggle_git_diff();
        assert_eq!(away.git(), (false, true));
        away.toggle_git_list();
        assert_eq!(away.git(), (true, false), "the diff comes back");
        away.toggle_git_diff();
        assert_eq!(away.git(), (false, true), "the list comes back");
        away.toggle_git_diff();
        assert_eq!(away.git(), (false, false));

        let both = r#"{ "put_away": { "git_list": true, "git_diff": true } }"#;
        let panel: SidePanel = serde_json::from_str(both).unwrap();
        assert_eq!(panel.put_away.git(), (true, false), "a file edited by hand");
    }
}
