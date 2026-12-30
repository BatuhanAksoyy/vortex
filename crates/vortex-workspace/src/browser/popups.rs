//! Windows a page opens. Each becomes a tab beside the page's own, once it
//! shows something; one that only sends a file does not.

use gpui_kit::{AsyncApp, Context, EventEmitter, WeakEntity, Window};
use vortex_browser::{DownloadState, PageEvent, Popup};

use super::{
    Browser,
    frame::at_home,
    live::{Connected, Open, State},
};

/// What a page does with windows, for the tabs it is one of.
pub(super) enum PageWindow {
    /// `take_window` has it.
    Opened,
    /// The page closed its own.
    Closed,
}

impl EventEmitter<PageWindow> for Browser {}

#[derive(Default)]
pub(super) struct Popups {
    waiting: Vec<Connected>,
    /// How many there have been.
    pub opened: usize,
}

impl Browser {
    pub(super) fn take_in(&self, popup: Popup, cx: &Context<Self>) {
        let State::Open(open) = &self.state else {
            return;
        };
        let (chrome, viewport) = (open.chrome.clone(), self.viewport);
        cx.spawn(async move |this, cx| {
            let (page, events) = match chrome.take_in(popup, viewport).await {
                Ok(taken) => taken,
                Err(error) => {
                    log::warn!("a window the page opened is gone: {error:#}");
                    return;
                }
            };
            let connected = (Open { chrome, page }, events);
            begin(&this, connected, cx).await;
        })
        .detach();
    }

    /// The next window the page opened.
    pub(super) fn take_window(&mut self) -> Option<Connected> {
        (!self.popups.waiting.is_empty()).then(|| self.popups.waiting.remove(0))
    }
}

/// Waits for what the window becomes. The page that opened it takes a file it
/// sends, as nothing else of the window would be seen.
async fn begin(this: &WeakEntity<Browser>, connected: Connected, cx: &mut AsyncApp) {
    while let Ok(event) = connected.1.recv().await {
        let over = match &event {
            PageEvent::Opened => {
                let _ = this.update(cx, |this, cx| {
                    this.popups.waiting.push(connected);
                    this.popups.opened += 1;
                    cx.emit(PageWindow::Opened);
                });
                return;
            }
            PageEvent::DownloadStarted { .. } => false,
            PageEvent::Download(progress) => progress.state != DownloadState::Running,
            _ => continue,
        };
        let told = at_home(this, cx, |this, window: &mut Window, cx| {
            this.on_request(event, window, cx);
        });
        if over || told.is_err() {
            return;
        }
    }
}
