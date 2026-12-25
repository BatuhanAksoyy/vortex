//! The editor's commands, and handing what it shows to the active chat.

use std::path::PathBuf;

use gpui_kit::{
    Context, Window,
    component::{WindowExt as _, notification::Notification},
};
use vortex_chat::{ChatView, Quote};
use vortex_project::LineChange;

use super::{Workspace, actions::Ask};
use crate::{editor_pane::EditorPane, pickers::Picked};

impl Workspace {
    pub fn change_lines(
        &mut self,
        change: LineChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_editor(window, cx, |pane, window, cx| {
            pane.change_lines(change, window, cx);
        });
    }

    /// Puts files with the message being written in the active chat, which
    /// gets the keyboard to go on writing.
    pub fn add_to_message(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_in_chat(window, cx, |chat, cx| chat.attach_paths(paths, cx));
    }

    /// Puts what is selected with the message and says where it is from: in
    /// the terminal while the keyboard is there, else in the editor, whose
    /// whole file goes with nothing selected.
    pub fn add_selection_to_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let terminal = self
            .terminal()
            .filter(|tabs| tabs.read(cx).has_focus(window, cx));
        if let Some(tabs) = terminal {
            match tabs.read(cx).selected(cx) {
                Some(quote) => self.quote(&quote, window, cx),
                None => tell("Select some text in the terminal first.", window, cx),
            }
            return;
        }
        let Some(project) = self.project(cx).cloned() else {
            return;
        };
        let pane = project.read(cx).active_editor(cx);
        let root = project.read(cx).root().to_owned();
        let Some((path, lines, text)) = pane.read(cx).selected_lines(cx) else {
            match self.active_file(cx) {
                Some(path) => self.add_to_message(vec![path], window, cx),
                None => tell("Open a file or select some text first.", window, cx),
            }
            return;
        };
        let name = vortex_sys::slashed(path.strip_prefix(&root).unwrap_or(&path));
        self.write_in_chat(window, cx, |chat, cx| {
            chat.attach_lines(&name, lines, &text, cx);
        });
    }

    /// Puts a text from elsewhere in Vortex with the message.
    pub fn quote(&mut self, quote: &Quote, window: &mut Window, cx: &mut Context<Self>) {
        self.write_in_chat(window, cx, |chat, cx| chat.attach_quote(quote, cx));
    }

    fn write_in_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut ChatView, &mut Context<ChatView>),
    ) {
        if self.active_chat.is_none() {
            tell(
                "Open a session first: the message is written there.",
                window,
                cx,
            );
            return;
        }
        self.uncover_chats(cx);
        self.in_chat(cx, act);
        self.focus_active_chat(window, cx);
    }

    /// Asks for the file to compare the one shown with.
    pub fn compare_active_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_file(cx).is_none() {
            tell("Open the file to compare first.", window, cx);
            return;
        }
        let asked = Ask {
            placeholder: "Compare with which file?",
            query: "",
            then: Self::compare_with,
        };
        self.pick_file(&asked, window, cx);
    }

    fn compare_with(&mut self, picked: Picked, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(one), Some(other)) = (self.active_file(cx), picked.file) else {
            return;
        };
        self.with_editor(window, cx, |_, window, cx| {
            EditorPane::compare([one, other], window, cx);
        });
    }
}

fn tell(what: &'static str, window: &mut Window, cx: &mut Context<Workspace>) {
    window.push_notification(Notification::info(what), cx);
}
