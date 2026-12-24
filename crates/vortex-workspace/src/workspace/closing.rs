//! Asks before a tab, a window or Vortex is closed with something that would
//! be lost: a session whose turn still runs stops there, with the messages
//! waiting for the turn, programs in its terminals end, and files edited
//! but not saved go back to what is
//! on disk.

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, ParentElement as _, Window,
    component::{
        TitleBar, WindowExt as _,
        button::{Button, ButtonVariant, ButtonVariants as _},
        dialog::{AlertDialog, DialogFooter},
    },
};

use super::Workspace;
use crate::{chat_panel::ChatPanel, editor_pane::Document, remote, updates::Updates, windows};

impl Workspace {
    pub(super) fn ask_to_close_chat(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = Asked {
            title: "Close this session?",
            verb: "Close",
            agents: usize::from(panel.read(cx).is_working(cx)),
            programs: panel.read(cx).programs(cx),
            unsaved: Vec::new(),
        };
        if asked.loses_nothing() {
            self.close_chat(panel, window, cx);
            return;
        }
        let (workspace, closed) = (cx.entity().downgrade(), panel.clone());
        ask(asked, window, cx, move |window, cx| {
            let _ = workspace.update(cx, |this, cx| this.close_chat(&closed, window, cx));
        });
    }

    /// The programs this window's terminals run.
    fn programs(&self, cx: &App) -> usize {
        let chats = self.chats.iter().map(|tab| tab.panel.read(cx));
        chats.map(|chat| chat.programs(cx)).sum()
    }

    /// The files edited in this window and not saved.
    fn unsaved(&self, cx: &App) -> Vec<Entity<Document>> {
        let projects = self.projects.iter().map(|(project, _)| project.read(cx));
        projects
            .flat_map(|project| project.editors(cx))
            .flat_map(|editor| editor.read(cx).unsaved(cx))
            .collect()
    }
}

/// Quits Vortex, asking first when something would be lost.
pub(crate) fn quit(window: &mut Window, cx: &mut App) {
    end_all(("Quit Vortex?", "Quit"), window, cx, |_, cx| cx.quit());
}

/// Starts the installed update in place of this version, asking first as
/// [`quit`] does.
pub(super) fn restart(updates: Entity<Updates>, window: &mut Window, cx: &mut App) {
    end_all(("Restart Vortex?", "Restart"), window, cx, move |_, cx| {
        updates.update(cx, Updates::restart);
    });
}

/// Does `end`, which ends every window, once nothing would be lost.
fn end_all(
    words: (&'static str, &'static str),
    window: &mut Window,
    cx: &mut App,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let asked = Asked::about(None, words, cx);
    if asked.loses_nothing() {
        end(window, cx);
    } else {
        ask(asked, window, cx, end);
    }
}

/// The bar whose buttons, where the system draws none, close the window
/// without asking it first.
pub(super) fn title_bar() -> TitleBar {
    TitleBar::new().on_close_window(|_, window, cx| {
        if may_close(window, cx) {
            window.remove_window();
        }
    })
}

/// Whether `window` may close now; if not, the user is asked, and closing it
/// is up to the answer.
pub(super) fn may_close(window: &mut Window, cx: &mut App) -> bool {
    let this = Some(window.window_handle());
    let asked = Asked::about(this, ("Close this window?", "Close"), cx);
    let may = asked.loses_nothing();
    if !may {
        ask(asked, window, cx, |window, _| window.remove_window());
    }
    may
}

/// What would be lost by `verb`.
#[derive(Clone)]
struct Asked {
    title: &'static str,
    verb: &'static str,
    /// The sessions at work.
    agents: usize,
    /// The programs running in terminals.
    programs: usize,
    unsaved: Vec<Entity<Document>>,
}

impl Asked {
    /// What closing `window`, or every one, would lose.
    fn about(
        window: Option<AnyWindowHandle>,
        (title, verb): (&'static str, &'static str),
        cx: &App,
    ) -> Self {
        let unsaved = windows::workspaces(window, cx)
            .flat_map(|workspace| workspace.read(cx).unsaved(cx))
            .collect();
        Self {
            title,
            verb,
            agents: remote::hub(cx).read(cx).working(window, cx),
            programs: windows::workspaces(window, cx)
                .map(|workspace| workspace.read(cx).programs(cx))
                .sum(),
            unsaved,
        }
    }

    fn loses_nothing(&self) -> bool {
        self.agents == 0 && self.programs == 0 && self.unsaved.is_empty()
    }

    fn description(&self, cx: &App) -> String {
        let agents = match self.agents {
            0 => String::new(),
            1 => "An agent is still working. This stops it, and messages waiting to be sent are \
                  lost."
                .to_owned(),
            count => format!(
                "{count} agents are still working. This stops them, and messages waiting to be \
                 sent are lost."
            ),
        };
        let files = match self.unsaved.as_slice() {
            [] => String::new(),
            [one] => format!("{} has changes that are not saved.", one.read(cx).title()),
            more => format!("{} files have changes that are not saved.", more.len()),
        };
        let programs = match self.programs {
            0 => String::new(),
            1 => "A program is still running in a terminal and ends too.".to_owned(),
            count => format!("{count} programs are still running in terminals and end too."),
        };
        let said = [files, agents, programs];
        let said: Vec<String> = said.into_iter().filter(|part| !part.is_empty()).collect();
        said.join(" ")
    }
}

/// Asks `asked`, in place of what else is asked in `window`, and does `end`
/// once agreed to and, if the user wants them kept, every file is saved.
fn ask(
    asked: Asked,
    window: &mut Window,
    cx: &mut App,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let description = asked.description(cx);
    window.close_all_dialogs(cx);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let dialog = dialog.title(asked.title).description(description.clone());
        if asked.unsaved.is_empty() {
            confirm(dialog, asked.verb, end.clone())
        } else {
            dialog.footer(save_first(&asked, end.clone()))
        }
    });
}

fn confirm(
    dialog: AlertDialog,
    verb: &'static str,
    end: impl Fn(&mut Window, &mut App) + 'static,
) -> AlertDialog {
    dialog
        .confirm()
        .ok_text(verb)
        .ok_variant(ButtonVariant::Danger)
        .on_ok(move |_, window, cx| {
            end(window, cx);
            true
        })
}

fn save_first(
    asked: &Asked,
    end: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> DialogFooter {
    let (unsaved, drop_them) = (asked.unsaved.clone(), end.clone());
    let discard = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        drop_them(window, cx);
    };
    let save = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        save_then(&unsaved, end.clone(), window, cx);
    };
    let cancel = Button::new("cancel-close").label("Cancel");
    DialogFooter::new()
        .child(
            Button::new("discard-changes")
                .label(format!("{} Without Saving", asked.verb))
                .on_click(discard),
        )
        .child(cancel.on_click(|_, window, cx| window.close_dialog(cx)))
        .child(
            Button::new("save-changes")
                .primary()
                .label(format!("Save and {}", asked.verb))
                .on_click(save),
        )
}

/// Saves `documents`, then does `end` unless one could not be saved.
fn save_then(
    documents: &[Entity<Document>],
    end: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let saves: Vec<_> = documents
        .iter()
        .map(|document| document.update(cx, |document, cx| document.save(window, cx)))
        .collect();
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        for save in saves {
            if !save.await {
                return;
            }
        }
        let _ = cx.update_window(handle, |_, window, cx| end(window, cx));
    })
    .detach();
}
