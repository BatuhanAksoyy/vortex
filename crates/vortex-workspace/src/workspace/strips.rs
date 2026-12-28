//! The strips the sessions' tabs stand in: how wide the tabs are, so that
//! all of them show while they can, and which strip is too short for its
//! tabs.

mod bar;
mod look;

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, Pixels, Window,
    component::dock::{DockArea, DockPlacement, DockSkin, PaneNode, PaneRef, PanelId},
    px,
};
use vortex_chat::COMPACT_BELOW;

use super::Workspace;
use crate::chat_panel::{Among, ChatPanel, Strip};

/// What the strip's buttons take, in a narrow chat and in any other.
const BUTTONS: (f32, f32) = (60., 180.);
/// What a tab's own edges take.
const EDGES: f32 = 50.;
/// The widest a tab's name is, and the narrowest that still tells one from
/// another.
const NAME: (f32, f32) = (230., 88.);

fn name_width(tabs: usize, room: Pixels) -> Pixels {
    let tabs = f32::from(u16::try_from(tabs.max(1)).unwrap_or(u16::MAX));
    px((f32::from(room) / tabs - EDGES)
        .clamp(NAME.1, NAME.0)
        .floor())
}

/// Whether all of `tabs` show. The only one does, however short its strip.
fn fits(tabs: usize, room: Pixels) -> bool {
    let wide = f32::from(u16::try_from(tabs).unwrap_or(u16::MAX));
    tabs <= 1 || px((NAME.1 + EDGES) * wide) <= room
}

pub(super) fn new_dock(window: &mut Window, cx: &mut App) -> Entity<DockArea> {
    cx.new(|cx| {
        let look = Rc::new(look::Look(DockSkin::new(cx)));
        DockArea::new("chats", None, window, cx).with_renderer(look)
    })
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
            let shown = shown.and_then(|shown| self.chat_in(shown));
            let Some(room) = shown.and_then(|chat| room_over(&chat, cx)) else {
                continue;
            };
            let width = name_width(tabs.len(), room);
            let fits = fits(tabs.len(), room);
            let chats: Vec<_> = tabs.into_iter().filter_map(|id| self.chat_in(id)).collect();
            let strip = Strip {
                name: width,
                crowd: (!fits).then(|| chats.iter().map(Entity::downgrade).collect()),
            };
            for chat in chats {
                chat.update(cx, |chat, cx| chat.set_strip(&strip, cx));
            }
        }
    }
}

/// What the strip over `chat`, the shown one of its group, has for tabs;
/// `None` while it was not drawn yet.
fn room_over(chat: &Entity<ChatPanel>, cx: &App) -> Option<Pixels> {
    let strip = chat.read(cx).width();
    let (few, all) = BUTTONS;
    let buttons = if strip < px(COMPACT_BELOW) { few } else { all };
    (strip > px(0.)).then(|| strip - px(buttons))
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
        let eight = name_width(8, px(1210.));
        assert!((eight + px(EDGES)) * 8. <= px(1210.), "{eight:?}");
        assert!(fits(8, px(1210.)));
        assert_eq!(name_width(40, px(900.)), px(NAME.1));
        assert!(!fits(40, px(900.)));
        assert!(fits(1, px(100.)), "a list of one leads nowhere");
    }
}
