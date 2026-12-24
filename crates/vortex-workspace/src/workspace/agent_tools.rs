//! Vortex's tools for the chats' agents. Each chat's agent gets a token of its
//! own, and a call carrying it goes to that chat: its browser, its terminals,
//! its commit review, or its project's settings.

use std::path::Path;

use async_channel::Receiver;
use gpui_kit::{App, Context, Entity, Task, WeakEntity, Window};
use vortex_bridge::{Bridge, Call, Reply, Request};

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
    chats: Vec<(String, WeakEntity<ChatPanel>)>,
    serving: Task<()>,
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
                tools.chats.push((token, panel.downgrade()));
                let chat = panel.read(cx).chat().clone();
                chat.update(cx, |chat, _| chat.set_tools(server));
                panel.update(cx, ChatPanel::settings_changed);
            }
            Err(error) => log::warn!("a chat gets no browser tools: {error:#}"),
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
            .find(|(token, _)| *token == call.token)
            .and_then(|(_, panel)| panel.upgrade());
        let Some(panel) = panel else {
            let _ = call.reply.try_send(Reply::failed("The chat is closed."));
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
            Request::Settings(request) => {
                let project = panel.read(cx).chat().read(cx).cwd().to_owned();
                let reply = self.settings_call(request, &project, window, cx);
                let _ = call.reply.try_send(reply);
            }
            Request::Browse(request) => {
                let tabs = self.agent_browser(&panel, window, cx);
                let agent = panel.read(cx).chat().read(cx).agent_name();
                tabs.update(cx, |tabs, cx| {
                    tabs.set_agent(vortex_chat::agent_title(agent));
                    tabs.serve(request, call.reply, window, cx);
                });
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

    /// The chat's browser, shown if the chat is the one the user is in.
    fn agent_browser(
        &mut self,
        panel: &Entity<ChatPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<BrowserTabs> {
        let id = panel.entity_id();
        let kept = self.browsers.iter().find(|(chat, _)| *chat == id);
        let browser = if let Some((_, browser)) = kept {
            browser.clone()
        } else {
            let browser = self.new_browser(panel, window, cx);
            self.browsers.push((id, browser.clone()));
            browser
        };
        let active = self.active_chat.as_ref() == Some(panel);
        let detached = browser.read(cx).is_detached();
        if active && !detached && !self.side_panel.is_open(Aside::Browser) {
            // So the user sees what the agent does; the keyboard stays put.
            self.side_panel.set_open(Aside::Browser, true);
            self.uncover_chats(cx);
            self.save_side_panel(cx);
            self.sync_aside(window, cx);
        }
        browser
    }
}
