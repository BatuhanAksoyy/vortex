//! The pages a phone asks for beyond the rows: a subagent's whole account,
//! a row that was cut, the subagents, the processes and the terminals. Each
//! is read when asked, never on a flush, since the relay bills every message.

use gpui_kit::Context;
use vortex_chat::RemoteProcess;
use vortex_remote::{AgentRow, FromPhone, PagePicture, ProcessRow, ToPhone};

use super::{Hub, sessions::entry_status};

/// A page is cut here, with a note, so one answer stays well inside a frame.
const PAGE_BYTES: usize = 64 * 1024;

/// A page as it is put together, before it is cut to what a frame takes.
#[derive(Default)]
pub(super) struct Page {
    /// What the phone asked for, as it asked.
    pub key: String,
    pub title: String,
    pub text: String,
    pub picture: Option<PagePicture>,
}

impl Hub {
    /// Answers a request for a page or a list.
    pub(super) fn on_page_request(&mut self, message: FromPhone, cx: &mut Context<Self>) {
        match message {
            FromPhone::Subagent { session, entry } => self.send_subagent(&session, entry, cx),
            FromPhone::Row { session, entry } => self.send_row(&session, entry, cx),
            FromPhone::Agents { session } => self.send_agents(&session, cx),
            FromPhone::Processes { session } => self.send_processes(&session, cx),
            FromPhone::Terminals { session } => self.send_terminals(&session, cx),
            FromPhone::File { session, path } => self.send_file(&session, path, cx),
            other => self.on_repo_request(other, cx),
        }
    }

    /// The whole of a row the phone has the start of.
    fn send_row(&self, session: &str, entry: u64, cx: &mut Context<Self>) {
        let page = self
            .chat_of(session, cx)
            .and_then(|(chat, _)| chat.read(cx).remote_row_page(entry));
        let Some((title, text)) = page else {
            return self.refuse("Vortex no longer has this message.".to_owned());
        };
        let page = Page {
            key: format!("row:{entry}"),
            title,
            text,
            picture: None,
        };
        self.send_page(session, page);
    }

    fn send_agents(&self, session: &str, cx: &mut Context<Self>) {
        let agents = self
            .chat_of(session, cx)
            .map(|(chat, _)| chat.read(cx).remote_agents());
        let agents = agents.unwrap_or_default().into_iter();
        self.tell(ToPhone::Agents {
            session: session.to_owned(),
            agents: agents
                .map(|agent| AgentRow {
                    entry: agent.id,
                    depth: agent.depth,
                    name: agent.name,
                    status: entry_status(agent.status),
                    says: agent.says,
                    stops: agent.stops,
                })
                .collect(),
        });
    }

    fn send_terminals(&self, session: &str, cx: &mut Context<Self>) {
        let panel = self.find(session).and_then(|chat| chat.panel.upgrade());
        let terminals = panel.and_then(|panel| {
            let tabs = panel.read(cx).terminals()?;
            Some(tabs.read(cx).phone_rows(cx))
        });
        self.tell(ToPhone::Terminals {
            session: session.to_owned(),
            terminals: terminals.unwrap_or_default(),
        });
    }

    pub(super) fn send_subagent(&self, session: &str, entry: u64, cx: &mut Context<Self>) {
        let page = self
            .chat_of(session, cx)
            .and_then(|(chat, _)| chat.read(cx).remote_subagent_page(entry));
        let (title, text) = page.unwrap_or_else(|| {
            (
                "Agent".to_owned(),
                "Vortex no longer has this agent.".to_owned(),
            )
        });
        let page = Page {
            key: format!("subagent:{entry}"),
            title,
            text,
            picture: None,
        };
        self.send_page(session, page);
    }

    pub(super) fn send_processes(&self, session: &str, cx: &mut Context<Self>) {
        let page = self.chat_of(session, cx).and_then(|(chat, _)| {
            let meter = chat.read(cx).process_meter()?.clone();
            meter.read(cx).remote_page(cx)
        });
        let (listed, more) = page.unwrap_or_default();
        self.tell(ToPhone::Processes {
            session: session.to_owned(),
            processes: listed.into_iter().map(process_row).collect(),
            more,
        });
    }

    pub(super) fn send_page(&self, session: &str, page: Page) {
        let shown = cut(&page.text);
        self.tell(ToPhone::Page {
            session: session.to_owned(),
            key: page.key,
            title: page.title,
            cut: shown.len() < page.text.len(),
            text: shown.to_owned(),
            picture: page.picture,
        });
    }
}

fn process_row(process: RemoteProcess) -> ProcessRow {
    ProcessRow {
        pid: process.pid,
        depth: process.depth,
        name: process.name,
        command: process.command,
        cpu: process.cpu,
        memory: process.memory,
        up: process.up,
        cwd: process.cwd,
    }
}

/// `text` as long as a page keeps, at a line where it can. The phone says
/// that there is more.
fn cut(text: &str) -> &str {
    if text.len() <= PAGE_BYTES {
        return text;
    }
    let mut end = PAGE_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let kept = &text[..end];
    kept.rfind('\n').map_or(kept, |at| &kept[..at])
}

#[cfg(test)]
mod tests {
    use super::{PAGE_BYTES, cut};

    #[test]
    fn a_long_page_is_cut_at_a_line() {
        let text = "ä\n".repeat(PAGE_BYTES);
        let page = cut(&text);
        assert!(page.len() <= PAGE_BYTES && page.ends_with('ä'));
        assert_eq!(cut("short"), "short");
    }
}
