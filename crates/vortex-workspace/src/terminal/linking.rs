//! Files and addresses in a terminal's output, which Ctrl and a click, or
//! Cmd on macOS, open.

use std::path::PathBuf;

use gpui_kit::{Context, Pixels, Point};
use vortex_chat::{LinkTarget, link_target};
use vortex_terminal::{Link, Stretch};

use super::{TerminalPanel, TerminalPanelEvent};

/// Where something on the screen leads.
#[derive(Clone, Debug, PartialEq, Eq)]
enum To {
    File(PathBuf, Option<u32>),
    /// A server on this computer.
    Page(String),
    /// Any other address, for the system.
    Web(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Leads {
    at: Vec<Stretch>,
    to: To,
}

impl Leads {
    /// The cells to underline.
    pub fn cells(&self) -> Vec<Stretch> {
        self.at.clone()
    }
}

impl TerminalPanel {
    /// What is at `position` that opens, if anything.
    pub(super) fn leads_at(&self, position: Point<Pixels>) -> Option<Leads> {
        let Link { target, at } = self.terminal()?.link_at(self.grid.spot(position))?;
        let to = self.leads_to(&target)?;
        Some(Leads { at, to })
    }

    fn leads_to(&self, target: &str) -> Option<To> {
        match link_target(target) {
            LinkTarget::Web if is_local(target) => Some(To::Page(target.to_owned())),
            LinkTarget::Web if ["http", "https"].iter().any(|it| has_scheme(target, it)) => {
                Some(To::Web(target.to_owned()))
            }
            LinkTarget::File(file) => {
                let (path, line) = file.under(self.home.folder.as_deref()?);
                path.is_file().then_some(To::File(path, line))
            }
            _ => None,
        }
    }

    pub(super) fn open_link(leads: Leads, cx: &mut Context<Self>) {
        match leads.to {
            To::File(path, line) => cx.emit(TerminalPanelEvent::OpenFile(path, line)),
            To::Page(url) => cx.emit(TerminalPanelEvent::OpenPage(url)),
            To::Web(url) => cx.open_url(&url),
        }
    }
}

fn has_scheme(target: &str, scheme: &str) -> bool {
    let rest = target.strip_prefix(scheme);
    rest.is_some_and(|rest| rest.starts_with("://"))
}

/// Whether `url` is of a server on this computer.
fn is_local(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    let host = match host.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        _ => host,
    };
    let local = ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"].contains(&host);
    matches!(scheme, "http" | "https") && (local || host.ends_with(".localhost"))
}

#[cfg(test)]
mod tests {
    use super::is_local;

    #[test]
    fn servers_on_this_computer_are_told_from_the_web() {
        for url in [
            "http://localhost:5173/",
            "http://127.0.0.1:8080",
            "https://app.localhost/x?y",
            "http://[::1]:3000/",
        ] {
            assert!(is_local(url), "{url}");
        }
        for url in [
            "https://example.com/localhost",
            "http://localhost.evil.com/",
            "http://me@localhost:80/",
            "ftp://localhost/",
        ] {
            assert!(!is_local(url), "{url}");
        }
    }
}
