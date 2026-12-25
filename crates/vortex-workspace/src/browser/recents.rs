//! The servers on this machine opened last, which an empty tab offers.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Global, TestSupportExt,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;

use super::{Browser, notice, refused::local_server};

const MOST: usize = 5;
const HINT: &str = "Enter an address, such as localhost:3000, to open a page.";

#[derive(Default)]
struct Recents {
    /// The newest first.
    addresses: Vec<String>,
    file: Option<PathBuf>,
}

impl Global for Recents {}

impl Recents {
    /// Kept beside the browsers' profile.
    fn of(profile: Option<&Path>) -> Self {
        let file = profile.map(|profile| profile.with_file_name("browser-recent.json"));
        let kept = file.as_deref().and_then(|file| std::fs::read(file).ok());
        let addresses = kept.and_then(|kept| serde_json::from_slice(&kept).ok());
        Self {
            addresses: addresses.unwrap_or_default(),
            file,
        }
    }

    /// Whether `address` was not the newest already.
    fn put_first(&mut self, address: String) -> bool {
        if self.addresses.first() == Some(&address) {
            return false;
        }
        self.addresses.retain(|kept| *kept != address);
        self.addresses.insert(0, address);
        self.addresses.truncate(MOST);
        true
    }
}

/// Remembers the server of `url`, if it is on this machine.
pub(super) fn note(url: &str, profile: Option<&Path>, cx: &mut App) {
    let Some(server) = local_server(url) else {
        return;
    };
    let scheme = url.split("://").next().unwrap_or("http");
    let address = format!("{scheme}://{server}/");
    if !cx.has_global::<Recents>() {
        cx.set_global(Recents::of(profile));
    }
    let recents = cx.global_mut::<Recents>();
    if !recents.put_first(address) {
        return;
    }
    let Some(file) = recents.file.clone() else {
        return;
    };
    let Ok(text) = serde_json::to_vec(&recents.addresses) else {
        return;
    };
    cx.background_spawn(async move {
        if let Err(error) = std::fs::write(&file, text) {
            log::warn!("cannot keep the addresses opened last: {error}");
        }
    })
    .detach();
}

impl Browser {
    /// An empty tab: what to do, and where the user was last.
    pub(super) fn render_blank(&self, cx: &Context<Self>) -> AnyElement {
        let read;
        let recents = if let Some(recents) = cx.try_global::<Recents>() {
            recents
        } else {
            read = Recents::of(self.profile.as_deref());
            &read
        };
        if recents.addresses.is_empty() {
            return notice(HINT, cx);
        }
        let buttons = recents.addresses.iter().enumerate().map(|(at, address)| {
            let url = address.clone();
            let shown = address.split("://").nth(1).unwrap_or(address);
            Button::new(("browser-recent", at))
                .ghost()
                .control()
                .label(shown.trim_end_matches('/').to_owned())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go_to(url.clone(), window, cx);
                }))
        });
        v_flex()
            .id("browser-recents")
            .test_support()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .text_color(cx.theme().muted_foreground)
            .child(div().text_center().child(HINT))
            .children(buttons)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_come_first_and_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut recents = Recents::of(Some(&dir.path().join("browser")));
        assert_eq!(recents.addresses, Vec::<String>::new());
        for port in [1, 2, 1, 3, 4, 5, 6] {
            assert!(recents.put_first(format!("http://localhost:{port}/")));
        }
        assert!(!recents.put_first("http://localhost:6/".into()));
        let ports: Vec<_> = recents.addresses.iter().map(|it| &it[17..18]).collect();
        assert_eq!(ports, ["6", "5", "4", "3", "1"]);
    }
}
