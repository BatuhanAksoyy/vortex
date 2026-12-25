//! A server on this machine that does not answer, as one not started yet.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, SharedString, TestSupportExt, Window,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
};
use vortex_browser::Page;
use vortex_chat::scale::ScaledButton as _;

use super::{Browser, agent::site, live::State};

/// What the browser says when nothing listens there.
const REFUSED: &str = "ERR_CONNECTION_REFUSED";

/// The server of `url`, when it is on this machine.
pub(super) fn local_server(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://").filter(|_| url.starts_with("http"))?;
    let server = rest.split(['/', '?', '#']).next()?;
    (site(url).is_none() && !server.is_empty()).then_some(server)
}

impl Browser {
    pub(super) fn navigate(&mut self, page: Page, url: String, cx: &mut Context<Self>) {
        self.refused = None;
        self.navigation = cx.spawn(async move |this, cx| {
            if let Err(error) = page.navigate(&url).await {
                let _ = this.update(cx, |this, cx| this.on_not_opened(&url, &error, cx));
            }
        });
    }

    pub(super) fn on_not_opened(
        &mut self,
        url: &str,
        error: &anyhow::Error,
        cx: &mut Context<Self>,
    ) {
        log::debug!("{error:#}");
        if error.to_string().contains(REFUSED) {
            self.refused = local_server(url).map(str::to_owned);
            cx.notify();
        }
    }

    /// Looks for the server again.
    pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.page().cloned() {
            self.navigate(page, self.url.clone(), cx);
            cx.notify();
        }
    }

    /// Has a tab for `url` that opens once it is seen.
    pub fn rest_at(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        self.url = url;
        self.state = State::PutAway;
        self.show_url(window, cx);
        cx.notify();
    }

    pub(super) fn render_refused(server: &str, cx: &Context<Self>) -> AnyElement {
        let said: SharedString = format!("{server} is not running yet.").into();
        v_flex()
            .id("browser-refused")
            .test_support()
            .aria_label(said.clone())
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .text_color(cx.theme().muted_foreground)
            .child(said)
            .child(
                Button::new("browser-retry")
                    .primary()
                    .control()
                    .label("Retry")
                    .on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_servers_on_this_machine_are_waited_for() {
        assert_eq!(
            local_server("http://localhost:5173/a?b"),
            Some("localhost:5173")
        );
        assert_eq!(local_server("https://example.com/"), None);
        assert_eq!(local_server("file:///tmp/a.html"), None);
        assert_eq!(local_server(""), None);
    }
}
