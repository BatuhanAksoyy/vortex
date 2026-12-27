//! Splitting the chats: a new group takes an even share of its row, and goes
//! below once beside would leave each too little to work in.

use gpui_kit::{
    Along as _, App, Axis, Context, Entity, Pixels, Window,
    base::Placement,
    component::dock::{DockPlacement, InsertTarget, NodeId, PaneNode, PaneRef, PaneTree, PanelId},
    px,
};

use super::Workspace;
use crate::chat_panel::ChatPanel;

/// Narrower, a chat's message box and tabs have no room.
const MIN_BESIDE: Pixels = px(360.);
/// Groups this near in width count as sized by Vortex, not by hand.
const EVEN_WITHIN: Pixels = px(8.);

/// The groups `node` shares its row or column with, itself included.
struct Line<'a> {
    split: NodeId,
    axis: Axis,
    groups: &'a [PaneNode],
}

impl Workspace {
    /// Adds the new chat `panel` in a group of its own at `placement` of the
    /// group `node`.
    pub(super) fn dock_split(
        &mut self,
        panel: &Entity<ChatPanel>,
        (node, placement): (NodeId, Placement),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Before the chat is a tab there, which has no size yet.
        let row = self.row_of(node, cx);
        self.dock_tab(panel, Some((node, None)), window, cx);
        self.split_off(panel, (node, placement, &row), window, cx);
    }

    /// Moves the tab `panel` into a group of its own at `placement` of the
    /// group `node`, in whose row the groups have the widths `row`.
    pub(super) fn split_off(
        &mut self,
        panel: &Entity<ChatPanel>,
        (node, placement, row): (NodeId, Placement, &[Pixels]),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = PanelId::from(panel.entity_id());
        let room = row.iter().copied().sum::<Pixels>();
        let beside = placement == Placement::Right;
        let share = room / (f32::from(u16::try_from(row.len()).unwrap_or(u16::MAX)) + 1.);
        let measured = row.iter().all(|width| *width > px(0.));
        let placement = if beside && measured && share < MIN_BESIDE {
            Placement::Bottom
        } else {
            placement
        };
        let target = InsertTarget::Split {
            node,
            placement,
            size: None,
        };
        // Moved, not `split_at`, which adds the panel beside `node` but
        // leaves it in the group it was added to as well.
        self.dock
            .update(cx, |dock, cx| dock.move_panel(panel, target, window, cx));
        if placement == Placement::Right && measured && is_even(row) {
            self.even_out(panel, vec![share; row.len() + 1], window, cx);
        }
    }

    /// Gives the groups in the row of `panel` the widths `sizes`, when they
    /// are as many.
    fn even_out(
        &self,
        panel: PanelId,
        sizes: Vec<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = self.group_of(panel, cx) else {
            return;
        };
        self.dock.update(cx, |dock, cx| {
            let root = dock.layout(DockPlacement::Center).map(PaneTree::root);
            let line = root.and_then(|root| line_of(root, node));
            let split = line.filter(|line| line.groups.len() == sizes.len());
            if let Some(split) = split.map(|line| line.split) {
                dock.set_split_sizes(split, sizes, window, cx);
            }
        });
    }

    /// The widths of the groups side by side in the row of `node`.
    pub(super) fn row_of(&self, node: NodeId, cx: &App) -> Vec<Pixels> {
        let dock = self.dock.read(cx);
        let root = dock.layout(DockPlacement::Center).map(PaneTree::root);
        let line = root.and_then(|root| line_of(root, node));
        let row = line.filter(|line| line.axis == Axis::Horizontal);
        let extent = |node: &PaneNode| self.extent(node, Axis::Horizontal, cx);
        if let Some(row) = row {
            return row.groups.iter().map(extent).collect();
        }
        let own = root.and_then(|root| find(root, node));
        own.map(extent).into_iter().collect()
    }

    /// How long `node` is along `axis`, by the chats it shows.
    fn extent(&self, node: &PaneNode, axis: Axis, cx: &App) -> Pixels {
        match node.kind() {
            PaneRef::Tabs { panels, active_ix } => {
                let shown = panels.get(active_ix).and_then(|id| self.chat_in(*id));
                shown.map_or(px(0.), |panel| {
                    let size = panel.read(cx).chat().read(cx).size();
                    size.along(axis)
                })
            }
            PaneRef::Split {
                axis: own,
                children,
                ..
            } => {
                let extents = children.iter().map(|child| self.extent(child, axis, cx));
                if own == axis {
                    extents.sum()
                } else {
                    extents.fold(px(0.), Pixels::max)
                }
            }
        }
    }

    pub(super) fn group_of(&self, panel: PanelId, cx: &App) -> Option<NodeId> {
        let dock = self.dock.read(cx);
        dock.layout(DockPlacement::Center)?.find_panel_node(panel)
    }

    /// The other chats in the group of `panel`.
    pub(super) fn tabs_beside(
        &self,
        panel: &Entity<ChatPanel>,
        cx: &App,
    ) -> Vec<Entity<ChatPanel>> {
        let id = PanelId::from(panel.entity_id());
        let dock = self.dock.read(cx);
        let group = self.group_of(id, cx).and_then(|node| {
            let tree = dock.layout(DockPlacement::Center)?;
            tree.find_node(node)
        });
        let Some(PaneRef::Tabs { panels, .. }) = group.map(PaneNode::kind) else {
            return Vec::new();
        };
        let others = panels.iter().filter(|other| **other != id);
        others.filter_map(|other| self.chat_in(*other)).collect()
    }

    /// Gives the groups of every row and column the same room again.
    pub fn even_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut splits = Vec::new();
        let dock = self.dock.read(cx);
        if let Some(tree) = dock.layout(DockPlacement::Center) {
            tree.root()
                .walk(&mut |node| splits.extend(self.even_sizes(node, cx)));
        }
        self.dock.update(cx, |dock, cx| {
            for (split, sizes) in splits {
                dock.set_split_sizes(split, sizes, window, cx);
            }
        });
    }

    /// The split `node`, if it is one, and the same size for each of its
    /// groups.
    fn even_sizes(&self, node: &PaneNode, cx: &App) -> Option<(NodeId, Vec<Pixels>)> {
        let PaneRef::Split { axis, children, .. } = node.kind() else {
            return None;
        };
        let count = u16::try_from(children.len().max(1)).ok()?;
        let share = self.extent(node, axis, cx) / f32::from(count);
        Some((node.id(), vec![share; children.len()]))
    }

    /// Goes to the chat shown in the group after the active one's, or with
    /// `back` before it, round to the other end.
    pub(super) fn focus_group(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let shown: Vec<Entity<ChatPanel>> = self.shown_chats(cx);
        let active = shown
            .iter()
            .position(|panel| Some(panel) == self.active_chat.as_ref());
        let next = match active {
            Some(active) if back => active.checked_sub(1).unwrap_or(shown.len() - 1),
            Some(active) => (active + 1) % shown.len(),
            None => 0,
        };
        if let Some(panel) = shown.get(next) {
            self.show_chat_panel(&panel.clone(), window, cx);
        }
    }
}

fn is_even(sizes: &[Pixels]) -> bool {
    let largest = sizes.iter().copied().fold(px(0.), Pixels::max);
    sizes.iter().all(|size| largest - *size <= EVEN_WITHIN)
}

fn find(root: &PaneNode, id: NodeId) -> Option<&PaneNode> {
    if root.id() == id {
        return Some(root);
    }
    match root.kind() {
        PaneRef::Split { children, .. } => children.iter().find_map(|child| find(child, id)),
        PaneRef::Tabs { .. } => None,
    }
}

fn line_of(root: &PaneNode, id: NodeId) -> Option<Line<'_>> {
    let PaneRef::Split { axis, children, .. } = root.kind() else {
        return None;
    };
    if children.iter().any(|child| child.id() == id) {
        return Some(Line {
            split: root.id(),
            axis,
            groups: children,
        });
    }
    children.iter().find_map(|child| line_of(child, id))
}
