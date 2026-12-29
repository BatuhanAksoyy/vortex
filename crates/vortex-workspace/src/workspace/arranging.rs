//! Going from one arrangement of the panels to another by name.

use gpui_kit::{
    Context, Window,
    component::{WindowExt as _, notification::Notification},
};

use super::Workspace;
use crate::{
    bar_commands::Room,
    commands::{ApplyLayout, DeleteLayout},
    name_prompt::{self, Question},
    panel_layouts::{Arrangement, Before, PanelLayouts, Ready},
    pickers::Destination,
    side_panel::{Aside, SidePanel},
};

#[derive(Default)]
pub(super) struct Arranging {
    before: Before,
    /// Counts the layouts turned to. Panels already open keep the sizes they
    /// have under their names, so each layout names them anew.
    pub(super) turned: usize,
    /// How wide the status bar is.
    pub(super) status_bar: Room,
}

impl Workspace {
    pub fn layout_for_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to_ready(Ready::Chat, window, cx);
    }

    pub fn layout_for_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to_ready(Ready::Review, window, cx);
    }

    pub fn layout_for_web(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to_ready(Ready::Web, window, cx);
    }

    fn turn_to_ready(&mut self, ready: Ready, window: &mut Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        let wanted = ready.arrangement(self.side_panel, width);
        self.arrange(ready.name(), wanted, window, cx);
    }

    /// Turns to the user's own layout `name`.
    pub(crate) fn apply_layout(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let kept = self.panel_layouts().map(|layouts| layouts.read());
        if let Some(wanted) = kept.and_then(|kept| kept.get(name).copied()) {
            self.arrange(name, wanted, window, cx);
        }
    }

    fn arrange(
        &mut self,
        name: &str,
        wanted: Arrangement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project(cx).is_none() {
            Self::needs_project(window, cx);
            return;
        }
        let now = Arrangement {
            panels: self.side_panel,
            maximized: self.side_maximized,
        };
        let next = self.arranging.before.turn_to(name, wanted, now);
        let mut panels: SidePanel = next.panels;
        panels.set_bar_width(self.side_panel.bar_width());
        self.side_panel = panels;
        self.side_maximized = next.maximized;
        self.arranging.turned += 1;
        self.set_browser_maximized(false, cx);
        if panels.is_open(Aside::Browser) {
            self.ask_for_browser();
        }
        self.save_side_panel(cx);
        self.lay_out_pages(cx);
        self.refresh_project(window, cx);
        self.sync_aside(window, cx);
        if let Some(tabs) = self.terminal().filter(|_| panels.is_open(Aside::Terminal)) {
            tabs.update(cx, |tabs, cx| tabs.wake(window, cx));
        }
        if next.maximized && panels.open {
            self.show_page(panels.page, window, cx);
        } else {
            self.focus_active_chat(window, cx);
        }
        cx.notify();
    }

    fn panel_layouts(&self) -> Option<PanelLayouts> {
        self.data_dir.as_deref().map(PanelLayouts::in_folder)
    }

    /// Asks what to keep the panels as they are now under.
    pub fn save_layout_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layouts) = self.panel_layouts() else {
            return;
        };
        let now = Arrangement {
            panels: self.side_panel,
            maximized: self.side_maximized,
        };
        let question = Question {
            title: "Save layout as".into(),
            action: "Save",
            initial: String::new(),
        };
        let submit =
            move |name: &str, _: &mut Window, _: &mut gpui_kit::App| layouts.keep(name, now);
        name_prompt::ask(question, submit, window, cx);
    }

    pub(crate) fn delete_layout(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(layouts) = self.panel_layouts() else {
            return;
        };
        let told = match layouts.delete(name) {
            Ok(()) => Notification::info(format!("Deleted the layout {name}.")),
            Err(error) => Notification::error(format!("Cannot delete the layout: {error:#}")),
        };
        window.push_notification(told, cx);
    }

    /// The user's own layouts for the command palette: to turn to, and to
    /// delete.
    pub(super) fn palette_layouts(&self) -> Vec<Destination> {
        let kept = self.panel_layouts().map(|layouts| layouts.read());
        let names: Vec<String> = kept.unwrap_or_default().into_keys().collect();
        let shown = names.iter().map(|name| Destination {
            label: format!("Layout: {name}").into(),
            action: Box::new(ApplyLayout(name.clone())),
        });
        let deleted = names.iter().map(|name| Destination {
            label: format!("Delete layout: {name}").into(),
            action: Box::new(DeleteLayout(name.clone())),
        });
        shown.chain(deleted).collect()
    }
}
