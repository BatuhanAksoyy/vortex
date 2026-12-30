//! One page in the running browser.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, bail};
use async_channel::Receiver;
use serde_json::{Value, json};

use crate::{
    clipboard,
    event::{Frame, PageEvent},
    guest,
    identity::Identity,
    input::{MouseInput, Wheel},
    keys::Key,
    native, permission,
    popup::Popup,
    transport::Transport,
};

/// Text stays sharp; a frame is some hundred kilobytes.
const JPEG_QUALITY: u8 = 90;
/// Wider than any panel, so frames are never scaled down.
const MAX_FRAME: u32 = 8192;

/// The selected text, in a field or on the page.
const SELECTION: &str = "(() => { const e = document.activeElement; \
    return e && typeof e.selectionStart === 'number' \
    ? e.value.slice(e.selectionStart, e.selectionEnd) \
    : String(getSelection()); })()";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    /// Laid out as on a phone.
    pub phone: bool,
}

/// Where the page is and where it can go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub url: String,
    pub title: String,
    back: Option<i64>,
    forward: Option<i64>,
}

impl History {
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.back.is_some()
    }

    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.forward.is_some()
    }

    fn parse(reply: &Value) -> Option<Self> {
        let entries = reply["entries"].as_array()?;
        let current = usize::try_from(reply["currentIndex"].as_u64()?).ok()?;
        let text = |key: &str| {
            entries[current][key]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        let id = |index: usize| entries.get(index)?["id"].as_i64();
        entries.get(current)?;
        // The blank page every tab starts with is nothing to go back to.
        let back = current
            .checked_sub(1)
            .filter(|index| *index > 0 || entries[*index]["url"] != "about:blank");
        Some(Self {
            url: text("url"),
            title: text("title"),
            back: back.and_then(id),
            forward: id(current + 1),
        })
    }
}

#[derive(Clone)]
pub struct Page {
    pub(crate) transport: Arc<Transport>,
    target: String,
    session: String,
    /// Where downloads arrive.
    pub(crate) received: Arc<Path>,
    /// What the page is told the browser is.
    identity: Identity,
    phone: Arc<AtomicBool>,
}

impl Page {
    pub(crate) async fn open(
        transport: Arc<Transport>,
        received: Arc<Path>,
        viewport: Viewport,
    ) -> anyhow::Result<(Self, Receiver<PageEvent>)> {
        // In a window of its own: a tab behind another one is not drawn.
        let create = json!({"url": "about:blank", "newWindow": true});
        let created = transport.call("Target.createTarget", create, None).await?;
        let target = text(&created, "targetId")?;
        let attach = json!({"targetId": target, "flatten": true});
        let attached = transport
            .call("Target.attachToTarget", attach, None)
            .await?;
        let session = text(&attached, "sessionId")?;
        Self::follow(transport, received, Popup { target, session }, viewport).await
    }

    /// Follows the page at the session of `held`, and lets it go on if it
    /// waits for that.
    pub(crate) async fn follow(
        transport: Arc<Transport>,
        received: Arc<Path>,
        held: Popup,
        viewport: Viewport,
    ) -> anyhow::Result<(Self, Receiver<PageEvent>)> {
        let Popup { target, session } = held;
        let version = transport.call("Browser.getVersion", json!({}), None);
        let identity = Identity::from_version(&version.await?)?;
        let (sender, events) = async_channel::unbounded();
        transport.listen(&session, &target, sender);
        let page = Self {
            transport,
            target,
            session,
            received,
            identity,
            phone: Arc::default(),
        };
        let ready = page.set_up(viewport);
        // A page that opens at once would be there before the browser tells
        // of it, and what is told of it is all Vortex goes by.
        for done in ready {
            done.recv().await.context("The browser has ended.")??;
        }
        Ok((page, events))
    }

    /// What it answers once events and scripts are in place.
    fn set_up(&self, viewport: Viewport) -> [Receiver<anyhow::Result<Value>>; 2] {
        let session = Some(&*self.session);
        let enabled = self.transport.ask("Page.enable", &json!({}), session);
        self.send("Inspector.enable", &json!({}));
        // Elements are picked through the last two.
        self.send("Network.enable", &json!({}));
        for domain in ["Runtime", "Log", "DOM", "Overlay", "Performance"] {
            self.send(&format!("{domain}.enable"), &json!({}));
        }
        let binding = json!({"name": guest::BINDING, "executionContextName": guest::WORLD});
        self.send("Runtime.addBinding", &binding);
        let script = json!({"source": guest::SOURCE, "worldName": guest::WORLD});
        self.send("Page.addScriptToEvaluateOnNewDocument", &script);
        // In the page's own world: that is where it calls what they stand in
        // for.
        for (binding, source) in [
            (permission::BINDING, permission::SOURCE),
            (native::BINDING, native::SOURCE),
            (clipboard::BINDING, clipboard::SOURCE),
        ] {
            self.send("Runtime.addBinding", &json!({"name": binding}));
            let script = json!({"source": source});
            self.send("Page.addScriptToEvaluateOnNewDocument", &script);
        }
        // A window without focus draws no caret and hides menus on hover.
        self.send(
            "Emulation.setFocusEmulationEnabled",
            &json!({"enabled": true}),
        );
        self.send("DeviceAccess.enable", &json!({}));
        self.resize(viewport);
        // The browser's own file dialog would not show without a window.
        let intercept = json!({"enabled": true});
        let method = "Page.setInterceptFileChooserDialog";
        let last = self.transport.ask(method, &intercept, session);
        self.send("Runtime.runIfWaitingForDebugger", &json!({}));
        [enabled, last]
    }

    /// Goes to `url`, which `normalize` gave.
    pub async fn navigate(&self, url: &str) -> anyhow::Result<()> {
        let reply = self.call("Page.navigate", json!({"url": url})).await?;
        match reply["errorText"].as_str() {
            // The user left for another page before this one came.
            None | Some("net::ERR_ABORTED") => Ok(()),
            Some(error) => bail!("Cannot open {url}: {error}"),
        }
    }

    pub fn reload(&self) {
        self.send("Page.reload", &json!({}));
    }

    pub fn stop(&self) {
        self.send("Page.stopLoading", &json!({}));
    }

    pub async fn history(&self) -> anyhow::Result<History> {
        let reply = self.call("Page.getNavigationHistory", json!({})).await?;
        History::parse(&reply).context("the browser sent no history")
    }

    pub fn go_back(&self, history: &History) {
        self.go_to(history.back);
    }

    pub fn go_forward(&self, history: &History) {
        self.go_to(history.forward);
    }

    fn go_to(&self, entry: Option<i64>) {
        if let Some(entry) = entry {
            self.send("Page.navigateToHistoryEntry", &json!({"entryId": entry}));
        }
    }

    pub(crate) fn is_phone(&self) -> bool {
        self.phone.load(Ordering::Relaxed)
    }

    pub fn resize(&self, viewport: Viewport) {
        self.phone.store(viewport.phone, Ordering::Relaxed);
        self.send(
            "Emulation.setUserAgentOverride",
            &self.identity.emulation(viewport.phone),
        );
        let metrics = json!({
            "width": viewport.width,
            "height": viewport.height,
            // The browser's own, which it was started with.
            "deviceScaleFactor": 0,
            "mobile": viewport.phone,
        });
        self.send("Emulation.setDeviceMetricsOverride", &metrics);
        let touch = json!({"enabled": viewport.phone});
        self.send("Emulation.setEmitTouchEventsForMouse", &touch);
    }

    /// Asks for frames from now on; each must be acknowledged. Refused for a
    /// moment after the page opened another document.
    pub async fn show(&self) -> anyhow::Result<()> {
        // A window another page opened may be a tab in front of that one,
        // and what is behind is not drawn.
        self.send("Page.bringToFront", &json!({}));
        // Frames the last document still sends would have it refused too.
        self.hide();
        let cast = json!({
            "format": "jpeg",
            "quality": JPEG_QUALITY,
            "maxWidth": MAX_FRAME,
            "maxHeight": MAX_FRAME,
        });
        self.call("Page.startScreencast", cast).await.map(drop)
    }

    pub fn hide(&self) {
        self.send("Page.stopScreencast", &json!({}));
    }

    /// Lets the browser send the next frame, so a slow reader gets fewer
    /// frames rather than late ones.
    pub fn acknowledge(&self, frame: &Frame) {
        let ack = json!({"sessionId": frame.ack});
        self.send("Page.screencastFrameAck", &ack);
    }

    pub fn mouse(&self, input: MouseInput) {
        self.send("Input.dispatchMouseEvent", &input.params());
    }

    pub fn wheel(&self, wheel: Wheel) {
        self.send("Input.dispatchMouseEvent", &wheel.params());
    }

    pub fn key_down(&self, key: &Key) {
        self.send("Input.dispatchKeyEvent", &key.down());
    }

    pub fn key_up(&self, key: &Key) {
        self.send("Input.dispatchKeyEvent", &key.up());
    }

    /// Shows `text` as being composed, before it is typed.
    pub fn compose(&self, text: &str) {
        let end = text.encode_utf16().count();
        let composition = json!({"text": text, "selectionStart": end, "selectionEnd": end});
        self.send("Input.imeSetComposition", &composition);
    }

    /// Types `text` at once, as pasting does.
    pub fn insert(&self, text: &str) {
        self.send("Input.insertText", &json!({"text": text}));
    }

    pub async fn selection(&self) -> anyhow::Result<String> {
        let evaluate = json!({"expression": SELECTION, "returnByValue": true});
        let reply = self.call("Runtime.evaluate", evaluate).await?;
        text(&reply["result"], "value")
    }

    pub fn close(&self) {
        self.transport.forget(&self.session);
        let close = json!({"targetId": self.target});
        self.transport.send("Target.closeTarget", &close, None);
    }

    pub(crate) fn send(&self, method: &str, params: &Value) {
        self.transport.send(method, params, Some(&self.session));
    }

    pub(crate) async fn call(&self, method: &str, params: Value) -> anyhow::Result<Value> {
        self.transport
            .call(method, params, Some(&self.session))
            .await
    }
}

/// The same browser as it is on a phone, for sites with pages of their own
/// for phones.
fn text(value: &Value, key: &str) -> anyhow::Result<String> {
    let text = value[key].as_str();
    Ok(text
        .with_context(|| format!("the browser sent no {key}"))?
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_blank_page_is_nothing_to_go_back_to() {
        let entry = |id: i64, url: &str| json!({"id": id, "url": url, "title": "T"});
        let entries = [
            entry(1, "about:blank"),
            entry(2, "http://a/"),
            entry(3, "http://b/"),
        ];
        let at = |index: usize| {
            History::parse(&json!({"currentIndex": index, "entries": entries})).unwrap()
        };
        assert!(!at(1).can_go_back());
        assert!(at(1).can_go_forward());
        assert!(at(2).can_go_back());
        assert!(!at(2).can_go_forward());
        assert_eq!(at(2).url, "http://b/");
        assert!(History::parse(&json!({"currentIndex": 9, "entries": entries})).is_none());
    }
}
