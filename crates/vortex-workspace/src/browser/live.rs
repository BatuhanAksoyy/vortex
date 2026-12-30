//! Opening a page, following it, and letting go of it.

use std::{path::Path, sync::Arc, time::Duration};

use async_channel::Receiver;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, AsyncApp, BackgroundExecutor, Context, Image, ImageFormat, Task, WeakEntity, Window,
    component::{WindowExt, notification::Notification},
};
use vortex_browser::{Chrome, Frame, History, Page, PageEvent};

use super::{Browser, BrowserEvent, frame::at_home, host, popups::PageWindow, recents};

/// How long a page nobody sees stays open after its last use.
const KEEP_HIDDEN: Duration = Duration::from_mins(10);
const SHOW_AGAIN: Duration = Duration::from_millis(30);
const SHOW_ATTEMPTS: usize = 100;

pub(super) enum State {
    Blank,
    Opening,
    /// Closed for going unseen, to be opened again when shown.
    PutAway,
    Open(Open),
    Failed(String),
}

/// An open page, which keeps the browser running.
pub(super) struct Open {
    pub chrome: Arc<Chrome>,
    pub page: Page,
}

/// A page and what it tells.
pub(super) type Connected = (Open, Receiver<PageEvent>);

impl Drop for Open {
    fn drop(&mut self) {
        self.page.close();
    }
}

impl Browser {
    pub(super) fn chrome_pid(&self) -> Option<u32> {
        match &self.state {
            State::Open(open) => open.chrome.pid(),
            State::Blank | State::Opening | State::PutAway | State::Failed(_) => None,
        }
    }

    pub(super) fn page(&self) -> Option<&Page> {
        match &self.state {
            State::Open(open) => Some(&open.page),
            State::Blank | State::Opening | State::PutAway | State::Failed(_) => None,
        }
    }

    /// Goes to `url`, starting the browser if it does not run.
    pub(super) fn go_to(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        self.url.clone_from(&url);
        if let Some(page) = self.page().cloned() {
            self.navigate(page, url, cx);
        } else {
            self.open(url, cx);
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn open(&mut self, url: String, cx: &mut Context<Self>) {
        let Some(profile) = self.profile.clone() else {
            self.fail("There is no folder to keep the browser's data in.", cx);
            return;
        };
        self.state = State::Opening;
        // Not bound to `window`: the browser may move to another one.
        self.follow = cx.spawn(async move |this, cx| {
            let (open, events) = match connect(&this, &profile, cx).await {
                Ok(connected) => connected,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.fail(&format!("{error:#}"), cx));
                    return;
                }
            };
            let shown = at_home(&this, cx, |this, window, cx| {
                this.opened(open, url, window, cx);
            });
            if shown.is_err() {
                return;
            }
            follow(&this, &events, cx).await;
            let _ = this.update(cx, Self::ended);
        });
        cx.notify();
    }

    fn opened(&mut self, open: Open, url: String, window: &mut Window, cx: &mut Context<Self>) {
        if host::note_profile(cx) {
            window.push_notification(Notification::info(OTHER_PROFILE), cx);
        }
        let page = open.page.clone();
        self.hold(open, cx);
        self.navigate(page, url, cx);
    }

    fn hold(&mut self, open: Open, cx: &mut Context<Self>) {
        // The panel may have been sized meanwhile.
        open.page.resize(self.viewport);
        self.restore_permissions(open.page.clone(), cx);
        self.state = State::Open(open);
        cx.notify();
    }

    /// Goes on with a window a page opened, whose document is there.
    pub(super) fn adopt(&mut self, opened: Connected, window: &mut Window, cx: &mut Context<Self>) {
        let (open, events) = opened;
        self.hold(open, cx);
        self.on_event(PageEvent::Opened, window, cx);
        self.close_when_unused(window, cx);
        self.follow = cx.spawn(async move |this, cx| {
            follow(&this, &events, cx).await;
            let _ = this.update(cx, Self::ended);
        });
    }

    /// The page's events ended: it closed itself, or the browser is gone.
    fn ended(&mut self, cx: &mut Context<Self>) {
        match &self.state {
            State::Open(open) if open.chrome.ended() => self.fail(CLOSED, cx),
            State::Open(_) => cx.emit(PageWindow::Closed),
            // Why is said already.
            State::Blank | State::Opening | State::PutAway | State::Failed(_) => {}
        }
    }

    fn fail(&mut self, message: &str, cx: &mut Context<Self>) {
        self.state = State::Failed(message.to_owned());
        self.loading = false;
        self.menu = None;
        self.dialog = None;
        self.drop_device_prompt();
        self.close_devices();
        self.drop_permission_requests();
        self.picking.on = false;
        self.unpainted.clear();
        self.ahead = false;
        self.downloads_failed();
        cx.notify();
    }

    /// Shows the page again, or stops drawing it; unseen for long, it closes
    /// and is opened anew when next shown.
    pub fn set_shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        self.unpainted.clear();
        self.ahead = false;
        self.close_when_unused(window, cx);
        if !shown {
            self.showing = Task::ready(());
            if let Some(page) = self.page() {
                page.hide();
            }
        } else if self.page().is_some() {
            self.show(cx);
        } else if matches!(self.state, State::PutAway) {
            self.open(self.url.clone(), cx);
        }
    }

    /// Lets a page nobody sees stay open for `KEEP_HIDDEN` from now on.
    pub(super) fn close_when_unused(&mut self, window: &Window, cx: &Context<Self>) {
        self.close_later = if self.shown {
            Task::ready(())
        } else {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(KEEP_HIDDEN).await;
                let _ = this.update_in(cx, Self::put_away);
            })
        };
    }

    fn show(&mut self, cx: &Context<Self>) {
        let Some(page) = self.page().cloned() else {
            return;
        };
        let executor = cx.background_executor().clone();
        self.showing = cx.background_spawn(show(page, executor));
    }

    fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page().is_none() {
            return;
        }
        // Opened anew, it would have neither.
        if self.is_downloading() || self.typing.typed {
            self.close_when_unused(window, cx);
            return;
        }
        self.follow = Task::ready(());
        self.navigation = Task::ready(());
        self.state = State::PutAway;
        self.menu = None;
        self.dialog = None;
        self.drop_device_prompt();
        self.close_devices();
        self.picking.on = false;
        self.let_go_of_picture(Some(window), cx);
    }

    /// A window keeps what it drew in its textures until told otherwise.
    pub(super) fn let_go_of_picture(&mut self, window: Option<&mut Window>, cx: &mut App) {
        if let Some((last, _)) = self.picture.take() {
            cx.drop_image(last, window);
        }
    }

    fn on_event(&mut self, event: PageEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PageEvent::Opened => {
                self.typing.typed = false;
                self.menu = None;
                // The document that asked is gone.
                self.drop_device_prompt();
                self.close_devices();
                self.drop_permission_requests();
                self.set_picking(false, cx);
                if self.shown {
                    self.show(cx);
                }
                self.read_history(window, cx);
                self.storage_changed(cx);
            }
            PageEvent::Navigated => self.read_history(window, cx),
            PageEvent::Loading(loading) => {
                // Before the new document runs.
                if loading {
                    self.console.clear();
                    self.clear_network();
                }
                self.loading = loading;
                cx.notify();
            }
            PageEvent::Popup(popup) => self.take_in(popup, cx),
            PageEvent::Crashed => self.fail("The page crashed.", cx),
            request => self.on_request(request, window, cx),
        }
    }

    fn read_history(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(page) = self.page().cloned() else {
            return;
        };
        self.reading = cx.spawn_in(window, async move |this, cx| {
            let Ok(history) = page.history().await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| this.arrived(history, window, cx));
        });
    }

    fn arrived(&mut self, history: History, window: &mut Window, cx: &mut Context<Self>) {
        if self.url != history.url {
            self.url.clone_from(&history.url);
            cx.emit(BrowserEvent::Moved);
        }
        recents::note(&history.url, self.profile.as_deref(), cx);
        self.history = history;
        self.show_url(window, cx);
        cx.notify();
    }

    fn draw(
        &mut self,
        frame: Frame,
        image: Arc<gpui_kit::RenderImage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let State::Open(open) = &self.state else {
            return;
        };
        let scale = open.chrome.scale();
        // One frame ahead of the window keeps the browser drawing meanwhile;
        // more than one, and it draws what is never seen.
        if self.ahead {
            self.unpainted.push(frame);
        } else {
            open.page.acknowledge(&frame);
            self.ahead = true;
        }
        if let Some((old, _)) = self.picture.replace((image, scale)) {
            cx.drop_image(old, Some(window));
        }
        cx.notify();
    }
}

const CLOSED: &str = "The browser ended. Enter an address to start it again.";
const OTHER_PROFILE: &str = "Another Vortex is open, so this one's browser keeps its own sign-ins.";
/// The last browser may still be closing, with the profile in use.
const CONNECT_ATTEMPTS: usize = 8;
const CONNECT_AGAIN: Duration = Duration::from_millis(500);

async fn connect(
    this: &WeakEntity<Browser>,
    profile: &Path,
    cx: &mut AsyncApp,
) -> anyhow::Result<Connected> {
    for _ in 0..CONNECT_ATTEMPTS {
        let (scale, viewport) = this.read_with(cx, |this, _| (this.scale, this.viewport))?;
        let chrome = cx.update(|cx| host::chrome(profile, scale, cx))?;
        match chrome.open_page(viewport).await {
            Ok((page, events)) => return Ok((Open { chrome, page }, events)),
            Err(error) if !chrome.ended() => return Err(error),
            Err(_) => cx.background_executor().timer(CONNECT_AGAIN).await,
        }
    }
    anyhow::bail!(CLOSED)
}

async fn show(page: Page, executor: BackgroundExecutor) {
    for _ in 0..SHOW_ATTEMPTS {
        if page.show().await.is_ok() {
            return;
        }
        executor.timer(SHOW_AGAIN).await;
    }
    log::warn!("the browser does not draw the page");
}

/// Failures to load show on the page itself.
/// Takes the page's events until it, or the browser, is gone.
async fn follow(this: &WeakEntity<Browser>, events: &Receiver<PageEvent>, cx: &mut AsyncApp) {
    while let Ok(event) = events.recv().await {
        // An event that falls between one window closing and the browser
        // moving to the next is skipped; the page goes on.
        if handle(this, event, cx).await.is_err() && this.upgrade().is_none() {
            break;
        }
    }
}

async fn handle(
    this: &WeakEntity<Browser>,
    event: PageEvent,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    let PageEvent::Frame(frame) = event else {
        return at_home(this, cx, |this, window, cx| {
            this.on_event(event, window, cx);
        });
    };
    let svg = cx.update(|cx| cx.svg_renderer());
    let (frame, image) = cx
        .background_executor()
        .spawn(async move {
            let jpeg = Image::from_bytes(ImageFormat::Jpeg, frame.jpeg.clone());
            let image = jpeg.to_image_data(svg);
            (frame, image)
        })
        .await;
    let image = match image {
        Ok(image) => image,
        Err(error) => {
            log::warn!("cannot read a picture of the page: {error:#}");
            return this.update(cx, |this, _| this.unpainted.push(frame));
        }
    };
    at_home(this, cx, |this, window, cx| {
        this.draw(frame, image, window, cx);
    })
}
