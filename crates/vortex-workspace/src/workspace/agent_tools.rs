//! Vortex's tools for the chats' agents. Each chat's agent gets a token of its
//! own, and a call carrying it goes to that chat: its browser, its terminals,
//! its commit review, its project's settings, or what the window shows beside
//! it.

use std::path::Path;

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Context, Entity, Task, WeakEntity, Window};
use vortex_bridge::{Bridge, Browse, Call, Reply, Request};

use super::Workspace;
use crate::{
    browser::BrowserTabs,
    chat_panel::{ChatPanel, Uncommitted},
    commit_review::CommitCall,
    side_panel::Aside,
};

pub(super) struct AgentTools {
    bridge: Bridge,
    /// Until the window serves them.
    calls: Option<Receiver<Call>>,
    chats: Vec<Served>,
    serving: Task<()>,
}

/// A chat whose agent has the tools.
struct Served {
    token: String,
    panel: WeakEntity<ChatPanel>,
    /// By another chat's agent, not by the user.
    started_by_agent: bool,
}

impl AgentTools {
    /// Listens beside the app's data in `dir`; without it, agents get no
    /// tools.
    pub(super) fn start(dir: &Path) -> Option<Self> {
        let started = std::env::current_exe()
            .and_then(|program| Bridge::start(dir, program).map_err(std::io::Error::other));
        match started {
            Ok((bridge, calls)) => Some(Self {
                bridge,
                calls: Some(calls),
                chats: Vec::new(),
                serving: Task::ready(()),
            }),
            Err(error) => {
                log::warn!("agents get no browser tools: {error:#}");
                None
            }
        }
    }

    /// The chats still open, each by the number agents know it by, which
    /// stays its own while the window is open.
    pub(super) fn open(&self) -> impl Iterator<Item = (usize, Entity<ChatPanel>)> {
        let numbered = self.chats.iter().zip(1..);
        numbered.filter_map(|(chat, number)| Some((number, chat.panel.upgrade()?)))
    }

    pub(super) fn number_of(&self, panel: &Entity<ChatPanel>) -> Option<usize> {
        let mut open = self.open();
        open.find_map(|(number, open)| (open == *panel).then_some(number))
    }

    fn of(&mut self, panel: &Entity<ChatPanel>) -> Option<&mut Served> {
        let mut chats = self.chats.iter_mut();
        chats.find(|chat| chat.panel == *panel)
    }

    pub(super) fn is_started_by_agent(&mut self, panel: &Entity<ChatPanel>) -> bool {
        self.of(panel).is_some_and(|chat| chat.started_by_agent)
    }

    pub(super) fn note_started_by_agent(&mut self, panel: &Entity<ChatPanel>) {
        if let Some(chat) = self.of(panel) {
            chat.started_by_agent = true;
        }
    }
}

impl Workspace {
    pub(super) fn serve_agent_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tools) = &mut self.agent_tools else {
            return;
        };
        let Some(calls) = tools.calls.take() else {
            return;
        };
        tools.serving = cx.spawn_in(window, async move |this, cx| {
            while let Ok(call) = calls.recv().await
                && this
                    .update_in(cx, |this, window, cx| this.on_tool_call(call, window, cx))
                    .is_ok()
            {}
        });
    }

    /// Gives the chat's agent the tools, before its first process starts.
    pub(super) fn give_tools(&mut self, panel: &Entity<ChatPanel>, cx: &mut Context<Self>) {
        let Some(tools) = &mut self.agent_tools else {
            return;
        };
        match tools.bridge.server() {
            Ok((server, token)) => {
                tools.chats.push(Served {
                    token,
                    panel: panel.downgrade(),
                    started_by_agent: false,
                });
                let chat = panel.read(cx).chat().clone();
                chat.update(cx, |chat, _| chat.set_tools(server));
                panel.update(cx, ChatPanel::settings_changed);
            }
            Err(error) => log::warn!("a session gets no browser tools: {error:#}"),
        }
    }

    /// What the chats beside `panel` changed and did not commit.
    fn others_uncommitted(&self, panel: &Entity<ChatPanel>, cx: &App) -> Vec<Uncommitted> {
        let others = self.chats.iter().map(|tab| &tab.panel);
        others
            .filter(|other| *other != panel)
            .filter_map(|other| other.read(cx).uncommitted(cx))
            .collect()
    }

    fn on_tool_call(&mut self, call: Call, window: &mut Window, cx: &mut Context<Self>) {
        let chats = self
            .agent_tools
            .as_ref()
            .map(|tools| tools.chats.as_slice());
        let panel = chats
            .unwrap_or_default()
            .iter()
            .find(|chat| chat.token == call.token)
            .and_then(|chat| chat.panel.upgrade());
        let Some(panel) = panel else {
            let _ = call.reply.try_send(Reply::failed("The session is closed."));
            return;
        };
        match call.request {
            Request::Commit {
                message,
                paths,
                folder,
            } => {
                let call = CommitCall {
                    message,
                    paths,
                    folder,
                    others: self.others_uncommitted(&panel, cx),
                    reply: call.reply,
                };
                panel.update(cx, |panel, cx| panel.ask_commit(call, window, cx));
            }
            Request::Window(request) => {
                let answer = self.window_call(&panel, request, window, cx);
                let told = cx.spawn(async move |_, _| {
                    let _ = call.reply.send(answer.await).await;
                });
                told.detach();
            }
            Request::Settings(request) => {
                let project = panel.read(cx).chat().read(cx).cwd().to_owned();
                let reply = self.settings_call(request, &project, window, cx);
                let _ = call.reply.try_send(reply);
            }
            Request::Browse(request) => {
                self.browse_call(&panel, (request, call.reply), window, cx);
            }
            Request::Terminal(request) => {
                // Not shown unasked: a command can run while the user reads.
                let tabs = self.chat_terminals(&panel, window, cx);
                let agent = panel.read(cx).chat().read(cx).agent_name();
                tabs.update(cx, |tabs, cx| {
                    tabs.set_agent(vortex_chat::agent_title(agent));
                    tabs.serve(request, &call.reply, window, cx);
                });
                self.terminal_seen_if_shown(&panel, &tabs, cx);
                cx.notify();
            }
        }
    }

    fn browse_call(
        &mut self,
        panel: &Entity<ChatPanel>,
        (request, reply): (Browse, Sender<Reply>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = panel.read(cx).chat().read(cx).cwd().to_owned();
        let request = match with_whole_paths(request, &root) {
            Ok(request) => request,
            Err(wrong) => {
                let _ = reply.try_send(Reply::failed(wrong));
                return;
            }
        };
        let tabs = self.agent_browser(panel, window, cx);
        let agent = panel.read(cx).chat().read(cx).agent_name();
        tabs.update(cx, |tabs, cx| {
            tabs.set_agent(vortex_chat::agent_title(agent));
            tabs.serve(request, reply, window, cx);
        });
    }

    /// The chat's browser, shown if the chat is the one the user is in.
    fn agent_browser(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserTabs> {
        let browser = self.chat_browser(panel, window, cx);
        let active = self.active_chat.as_ref() == Some(panel);
        let detached = browser.read(cx).is_detached();
        if active && !detached && self.browser(cx).is_none() {
            // So the user sees what the agent does; the keyboard stays put.
            self.side_panel.set_open(Aside::Browser, true);
            self.ask_for_browser();
            self.uncover_chats(cx);
            self.save_side_panel(cx);
            self.sync_aside(window, cx);
        }
        browser
    }
}

/// `request` with the files to upload as the browser finds them; none may
/// be outside the project folder, `root`.
fn with_whole_paths(request: Browse, root: &Path) -> Result<Browse, String> {
    let Browse::Upload { target, files } = request else {
        return Ok(request);
    };
    let root = vortex_sys::canonical(root).map_err(|error| error.to_string())?;
    let whole = files.iter().map(|file| {
        let whole = vortex_sys::canonical(&root.join(file)).ok();
        let whole = whole.filter(|whole| whole.starts_with(&root) && whole.is_file());
        let shown = vortex_sys::slashed(file);
        whole.ok_or_else(|| format!("{shown} is not a file in the project folder."))
    });
    let files = whole.collect::<Result<_, _>>()?;
    Ok(Browse::Upload { target, files })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_the_project_are_uploaded() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("a.png"), "x").unwrap();
        std::fs::write(dir.path().join("secret"), "x").unwrap();
        let upload = |file: &str| {
            let files = vec![file.into()];
            with_whole_paths(Browse::Upload { target: 1, files }, &root)
        };
        let Ok(Browse::Upload { files, .. }) = upload("a.png") else {
            panic!("the project's own is taken");
        };
        assert!(files[0].is_absolute());
        for outside in ["../secret", "missing.png", "."] {
            assert!(upload(outside).is_err(), "{outside}");
        }
        assert_eq!(
            with_whole_paths(Browse::Snapshot, &root),
            Ok(Browse::Snapshot)
        );
    }
}
