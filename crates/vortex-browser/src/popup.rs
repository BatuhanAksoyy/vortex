//! Windows a page opens: each is a page of its own, tied to the one that
//! opened it, as signing in through a window needs.

use async_channel::Receiver;
use serde_json::{Value, json};

use crate::{
    Chrome, Page, Viewport,
    console::{ConsoleEntry, Level},
    event::PageEvent,
};

/// A window a page opened. It waits, with nothing of it run, until it is
/// taken in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    pub(crate) target: String,
    pub(crate) session: String,
}

impl Popup {
    /// The window in the browser's word that it holds `params`' target.
    pub(crate) fn parse(params: &Value) -> Option<Self> {
        Some(Self {
            target: params["targetInfo"]["targetId"].as_str()?.to_owned(),
            session: params["sessionId"].as_str()?.to_owned(),
        })
    }
}

/// Holds each window the browser opens until Vortex follows it, so nothing
/// of it is missed.
pub(crate) fn hold_new() -> Value {
    json!({
        "autoAttach": true,
        "waitForDebuggerOnStart": true,
        "flatten": true,
        "filter": [{"type": "page"}],
    })
}

/// A browser shows no window a page opens without the user having done
/// anything in it.
pub(crate) fn refused(url: &str) -> PageEvent {
    let text = format!("A window the page opened by itself was blocked: {url}");
    PageEvent::Console(ConsoleEntry::new(Level::Warning, &text, None))
}

impl Chrome {
    /// Follows the window a page opened and lets it go on. Its events end
    /// when it closes, as it may do by itself.
    ///
    /// # Errors
    /// When the window or the browser is gone.
    pub async fn take_in(
        &self,
        popup: Popup,
        viewport: Viewport,
    ) -> anyhow::Result<(Page, Receiver<PageEvent>)> {
        let (transport, received) = self.parts();
        Page::follow(transport, received, popup, viewport).await
    }
}

#[cfg(test)]
mod installed;
