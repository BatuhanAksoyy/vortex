//! How wide the sessions' tabs are: as wide as the others of their strip,
//! and narrow enough that all of them show while they can.

use gpui_kit::{
    Context, Pixels,
    component::dock::{DockPlacement, PaneNode, PaneRef, PanelId},
    px,
};

use super::Workspace;
use crate::chat_panel::Among;

/// What the strip's buttons and a tab's own edges take.
const BUTTONS: f32 = 130.;
const EDGES: f32 = 44.;
/// The widest a tab's name is, and the narrowest that still tells one from
/// another.
const NAME: (f32, f32) = (230., 64.);

fn name_width(tabs: usize, strip: Pixels) -> Pixels {
    let tabs = f32::from(u16::try_from(tabs.max(1)).unwrap_or(u16::MAX));
    let each = (f32::from(strip) - BUTTONS) / tabs - EDGES;
    px(each.clamp(NAME.1, NAME.0).floor())
}

impl Workspace {
    /// Tells each tab how it stands among the others.
    pub(super) fn sync_tabs(&self, cx: &mut Context<Self>) {
        let mut projects = self.chats.iter().map(|tab| tab.panel.read(cx).project());
        let first = projects.next();
        let one_project = projects.all(|project| Some(project) == first);
        let mut agents = self.chats.iter().map(|tab| tab.panel.read(cx).agent(cx));
        let first = agents.next();
        let among = Among {
            alone: self.chats.len() == 1,
            one_project,
            several_harnesses: agents.any(|agent| Some(agent) != first),
        };
        for tab in &self.chats {
            tab.panel.update(cx, |panel, cx| panel.set_among(among, cx));
        }
        let mut groups = Vec::new();
        if let Some(tree) = self.dock.read(cx).layout(DockPlacement::Center) {
            every_group(tree.root(), &mut groups);
        }
        for (tabs, shown) in groups {
            let strip = shown.and_then(|shown| self.chat_in(shown));
            let strip = strip.map(|chat| chat.read(cx).width());
            // Not drawn yet, it has no width.
            let Some(strip) = strip.filter(|width| *width > px(0.)) else {
                continue;
            };
            let width = name_width(tabs.len(), strip);
            for chat in tabs.into_iter().filter_map(|id| self.chat_in(id)) {
                chat.update(cx, |chat, cx| chat.set_tab_width(width, cx));
            }
        }
    }
}

/// The tabs of each strip, and the one it shows.
fn every_group(node: &PaneNode, groups: &mut Vec<(Vec<PanelId>, Option<PanelId>)>) {
    match node.kind() {
        PaneRef::Split { children, .. } => {
            for child in children {
                every_group(child, groups);
            }
        }
        PaneRef::Tabs { panels, active_ix } => {
            groups.push((panels.to_vec(), panels.get(active_ix).copied()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_tabs_share_the_strip_down_to_a_width_that_can_be_read() {
        assert_eq!(name_width(1, px(900.)), px(NAME.0));
        let eight = name_width(8, px(1390.));
        assert!((eight + px(EDGES)) * 8. <= px(1390. - BUTTONS), "{eight:?}");
        assert_eq!(name_width(40, px(900.)), px(NAME.1));
    }
}
