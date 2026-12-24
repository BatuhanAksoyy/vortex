//! The Git page of a folder whose repository cannot be read, or that is in
//! none: what that means, and the button that helps, in place of the page.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, SharedString, TestSupportExt,
    component::{
        ActiveTheme, Disableable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex, v_flex,
    },
    div, px, rems,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_git::Trouble;

use super::{GitPage, committing::Done};
use crate::repo_status::RepoStatus;

const WIDTH: f32 = 360.;
const DETAILS_HEIGHT_REMS: f32 = 8.;
const DOWNLOADS: &str = "https://git-scm.com/downloads";
const HOW_TO_INSTALL: &str = if cfg!(target_os = "macos") {
    "Run xcode-select --install in a terminal, or download it."
} else if cfg!(windows) {
    "Download it, install it, then start Vortex again."
} else {
    "Install the git package with your system's package manager, or see how for your system."
};

/// What a folder's first repository starts with.
#[derive(Default)]
pub(super) struct Beginning {
    /// What is in the folder that commits are better without.
    left_out: Vec<&'static str>,
    /// The user wants those in the commits all the same.
    keeps_all: bool,
}

/// What the page says, and what it offers.
struct Told {
    said: String,
    more: Option<String>,
    act: Option<Button>,
    /// git's own words help here.
    details: bool,
}

impl GitPage {
    pub(super) fn look_for_left_out(&mut self, cx: &Context<Self>) {
        let repo = self.repo.read(cx);
        let none = repo
            .unread()
            .is_some_and(|unread| unread.trouble.as_ref() == Some(&Trouble::NoRepository));
        self.beginning.left_out = if none {
            vortex_git::best_ignored(repo.project())
        } else {
            Vec::new()
        };
    }

    /// `None` with a repository, and while it is not known.
    pub(super) fn render_unread(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let unread = self.repo.read(cx).unread()?;
        let told = match &unread.trouble {
            // The folder is not there, which `said` tells.
            None => Told {
                said: unread.said.clone(),
                more: None,
                act: None,
                details: false,
            },
            Some(trouble) => self.told(trouble, cx),
        };
        let muted = cx.theme().muted_foreground;
        let said = SharedString::from(told.said);
        let again = Button::new("git-again")
            .ghost()
            .control()
            .label("Try Again")
            .on_click(cx.listener(|this, _, _, cx| {
                this.repo.update(cx, RepoStatus::refresh);
            }));
        let asks = matches!(unread.trouble, Some(Trouble::NoRepository));
        let page = v_flex()
            .max_w(px(WIDTH))
            .items_center()
            .gap_3()
            .child(
                div()
                    .id("git-unread")
                    .test_support()
                    .aria_label(said.clone())
                    .child(said),
            )
            .children(told.more.map(|more| div().text_color(muted).child(more)))
            .children(self.render_left_out(cx))
            .child(
                h_flex()
                    .gap_2()
                    .children(told.act)
                    .children((!asks).then_some(again)),
            )
            .children(told.details.then(|| Self::render_details(&unread.said, cx)))
            .children(self.render_write_error(cx));
        Some(
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .p_4()
                .text_sm()
                .text_center()
                .child(page)
                .into_any_element(),
        )
    }

    fn told(&self, trouble: &Trouble, cx: &Context<Self>) -> Told {
        let button = |id, label| {
            let button = Button::new(id).primary().control().label(label);
            button.disabled(self.write.is_some())
        };
        let told = |said: &str, more: Option<String>, act| Told {
            said: said.to_owned(),
            more,
            act,
            details: *trouble != Trouble::NoRepository && *trouble != Trouble::NoGit,
        };
        match trouble {
            Trouble::NoRepository => {
                let init = button("git-init", "Initialize Repository");
                let init = init.on_click(cx.listener(|this, _, window, cx| {
                    this.init(window, cx);
                }));
                told("This folder is not in a git repository.", None, Some(init))
            }
            Trouble::NotTrusted(path) => {
                let more = format!(
                    "Trusting it adds {path} to safe.directory in your git settings, which \
                     lets git run the hooks and settings of this repository."
                );
                let path = path.clone();
                let trust = button("git-trust", "Trust This Folder");
                let trust = trust.on_click(cx.listener(move |this, _, window, cx| {
                    let path = path.clone();
                    let trust = move |folder: &Path| vortex_git::trust(folder, &path);
                    this.write(window, cx, Done::Staging, trust);
                }));
                let said = "Git does not trust this folder because another user owns it.";
                told(said, Some(more), Some(trust))
            }
            Trouble::NoGit => {
                let get = button("git-download", "Get Git");
                let get = get.on_click(|_, _, cx| cx.open_url(DOWNLOADS));
                let more = HOW_TO_INSTALL.to_owned();
                told("Git is not installed.", Some(more), Some(get))
            }
            Trouble::Broken(folder) => {
                let folder = folder.display();
                let said = format!("Git cannot read the repository in {folder}.");
                told(&said, None, None)
            }
            Trouble::Other => told("Git cannot read this repository.", None, None),
        }
    }

    /// What a new repository leaves out, which the user can take back.
    fn render_left_out(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let names = &self.beginning.left_out;
        (!names.is_empty()).then(|| {
            Checkbox::new("git-leave-out")
                .label(format!("Leave {} out of commits", listed(names)))
                .checked(!self.beginning.keeps_all)
                .on_click(cx.listener(|this, leave: &bool, _, cx| {
                    this.beginning.keeps_all = !leave;
                    cx.notify();
                }))
        })
    }

    fn init(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let beginning = std::mem::take(&mut self.beginning);
        self.write(window, cx, Done::Staging, move |folder| {
            vortex_git::init(folder)?;
            if !beginning.keeps_all && !beginning.left_out.is_empty() {
                let names = beginning.left_out.iter().map(|name| (*name).to_owned());
                vortex_git::ignore(folder, &names.collect::<Vec<_>>())?;
            }
            Ok(())
        });
    }

    fn render_details(said: &str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let said = SharedString::from(said.to_owned());
        v_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .id("git-details")
                    .test_support()
                    .aria_label(said.clone())
                    .max_h(rems(DETAILS_HEIGHT_REMS))
                    .overflow_y_scroll()
                    .p_2()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .text_left()
                    .text_caption()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(theme.muted_foreground)
                    .child(said.clone()),
            )
            .child(
                Button::new("git-details-copy")
                    .ghost()
                    .control()
                    .label("Copy Details")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(said.to_string()));
                    }),
            )
    }
}

/// `a, b and c`
pub(super) fn listed<S: AsRef<str>>(names: &[S]) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_owned(),
        [first @ .., last] => {
            let first: Vec<&str> = first.iter().map(AsRef::as_ref).collect();
            format!("{} and {}", first.join(", "), last.as_ref())
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_are_listed_in_words() {
        assert_eq!(super::listed(&["a"]), "a");
        assert_eq!(super::listed(&["a", "b", "c"]), "a, b and c");
    }
}
