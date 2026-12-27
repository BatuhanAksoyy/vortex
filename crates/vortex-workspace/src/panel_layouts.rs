//! The panels around the chats as the user arranged them, kept under names:
//! which are open, on which page and how large. Where each panel sits stays
//! as the settings say, and the sessions are not part of it.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use crate::side_panel::{Aside, Page, SidePanel};

/// How much of the window a page to review takes.
const REVIEW_SHARE: f32 = 0.62;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    pub panels: SidePanel,
    /// The side panel fills the window.
    #[serde(default)]
    pub maximized: bool,
}

/// The layouts Vortex has by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    /// Only the chats.
    Chat,
    /// The changes, wide, beside a narrow chat.
    Review,
    /// The browser and the terminal around the chat.
    Web,
}

impl Ready {
    pub const ALL: [Self; 3] = [Self::Chat, Self::Review, Self::Web];

    pub fn name(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Review => "Review",
            Self::Web => "Web",
        }
    }

    /// The layout in a window `width` wide whose panels are sized as in
    /// `now`.
    pub fn arrangement(self, now: SidePanel, width: f32) -> Arrangement {
        let mut panels = now;
        panels.open = self == Self::Review;
        for aside in [Aside::Browser, Aside::Terminal] {
            panels.set_open(aside, self == Self::Web);
        }
        if self == Self::Review {
            panels.page = Page::Git;
            panels.put_away = now.put_away.with_git_shown();
            panels.page_width = Some(width * REVIEW_SHARE);
        }
        Arrangement {
            panels,
            maximized: false,
        }
    }
}

/// The user's own layouts, by name.
pub struct PanelLayouts(PathBuf);

impl PanelLayouts {
    /// Kept in the data folder `dir`.
    pub fn in_folder(dir: &Path) -> Self {
        Self(dir.join("panel-layouts.json"))
    }

    /// Read each time, as every window changes the same ones; a missing or
    /// damaged file has none.
    pub fn read(&self) -> BTreeMap<String, Arrangement> {
        let text = std::fs::read_to_string(&self.0).ok();
        let kept = text.and_then(|text| serde_json::from_str(&text).ok());
        kept.unwrap_or_default()
    }

    /// Keeps `arrangement` as `name`, in place of the one that had it.
    pub fn keep(&self, name: &str, arrangement: Arrangement) -> anyhow::Result<()> {
        anyhow::ensure!(!name.is_empty(), "Give the layout a name.");
        let ready = Ready::ALL.into_iter().map(Ready::name);
        for taken in ready {
            anyhow::ensure!(
                !taken.eq_ignore_ascii_case(name),
                "{taken} is one of Vortex's own layouts."
            );
        }
        let mut kept = self.read();
        kept.insert(name.to_owned(), arrangement);
        self.write(&kept)
    }

    pub fn delete(&self, name: &str) -> anyhow::Result<()> {
        let mut kept = self.read();
        kept.remove(name);
        self.write(&kept)
    }

    fn write(&self, kept: &BTreeMap<String, Arrangement>) -> anyhow::Result<()> {
        std::fs::write(&self.0, serde_json::to_string_pretty(kept)?)
            .with_context(|| format!("cannot write {}", self.0.display()))
    }
}

/// What the last layout took the place of.
#[derive(Default)]
pub struct Before(Option<(String, Arrangement)>);

impl Before {
    /// What to show for layout `name`, which arranges things as `wanted`:
    /// that, or on asking for the same one again, what was there before it.
    pub fn turn_to(&mut self, name: &str, wanted: Arrangement, now: Arrangement) -> Arrangement {
        match self.0.take() {
            Some((last, before)) if last == name => before,
            // From one layout to the next, the way back stays the first's:
            // what the user had arranged by hand.
            Some((_, before)) => {
                self.0 = Some((name.to_owned(), before));
                wanted
            }
            None => {
                self.0 = Some((name.to_owned(), now));
                wanted
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_hand() -> Arrangement {
        let mut panels = SidePanel::default();
        panels.open = true;
        panels.page_width = Some(500.);
        panels.set_open(Aside::Terminal, true);
        Arrangement {
            panels,
            maximized: false,
        }
    }

    #[test]
    fn a_layout_is_kept_under_its_name_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let layouts = PanelLayouts::in_folder(dir.path());
        assert!(layouts.read().is_empty());
        layouts.keep("Pair", by_hand()).unwrap();
        assert_eq!(layouts.read()["Pair"], by_hand());
        assert!(layouts.keep("review", by_hand()).is_err());
        assert!(layouts.keep("", by_hand()).is_err());
        layouts.delete("Pair").unwrap();
        assert!(layouts.read().is_empty());
    }

    #[test]
    fn the_same_layout_again_goes_back() {
        let mut before = Before::default();
        let arranged = |ready: Ready| ready.arrangement(by_hand().panels, 1000.);
        let (review, web) = (arranged(Ready::Review), arranged(Ready::Web));
        assert_eq!(before.turn_to("Review", review, by_hand()), review);
        assert_eq!(before.turn_to("Web", web, review), web);
        assert_eq!(before.turn_to("Web", web, web), by_hand());
        assert_eq!(before.turn_to("Web", web, by_hand()), web, "and on again");
    }

    #[test]
    fn each_of_vortexs_own_opens_what_it_is_for() {
        let of = |ready: Ready| ready.arrangement(by_hand().panels, 1000.).panels;
        let asides =
            |panels: SidePanel| [Aside::Browser, Aside::Terminal].map(|it| panels.is_open(it));
        assert_eq!(
            (of(Ready::Chat).open, asides(of(Ready::Chat))),
            (false, [false; 2])
        );
        assert_eq!(
            (of(Ready::Web).open, asides(of(Ready::Web))),
            (false, [true; 2])
        );
        let review = of(Ready::Review);
        assert_eq!(
            (review.open, review.page, asides(review)),
            (true, Page::Git, [false; 2])
        );
        assert_eq!(review.page_width, Some(620.));
    }
}
