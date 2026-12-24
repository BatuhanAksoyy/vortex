//! A dialog for a session in a worktree of its own: the branch it starts
//! from and its name, or one of the repository's worktrees that is there
//! already.

use std::{path::PathBuf, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FontWeight, SharedString, Subscription, TestSupportExt, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        select::{SearchableVec, Select, SelectState},
        v_flex,
    },
    div, px,
};
use vortex_chat::scale::ScaledText as _;

const WORKTREES_HEIGHT: f32 = 200.;

/// What can be chosen from, read from the repository.
pub struct Offered {
    /// Local branches first, then those of the remotes.
    pub branches: Vec<String>,
    /// The one checked out in the project.
    pub current: Option<String>,
    /// The name of each other checkout, and the folder in it to work in.
    pub there: Vec<(String, PathBuf)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    New(New),
    There(PathBuf),
}

/// A new one from this branch, named by the user or left to Vortex.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct New {
    pub start: Option<String>,
    pub name: Option<String>,
}

type Submit = Rc<dyn Fn(Chosen, &mut Window, &mut App)>;

struct NewWorktree {
    start: Entity<SelectState<SearchableVec<SharedString>>>,
    name: Entity<InputState>,
    there: Vec<(String, PathBuf)>,
    submit: Submit,
    _entered: Subscription,
}

pub fn ask(
    offered: Offered,
    submit: impl Fn(Chosen, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| NewWorktree::new(offered, Rc::new(submit), window, cx));
    let name = view.read(cx).name.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("New session in a worktree")
            .child(view.clone())
            // Enter also confirms the dialog; the view closes it itself.
            .on_ok(|_, _, _| false)
    });
    name.update(cx, |name, cx| name.focus(window, cx));
}

impl NewWorktree {
    fn new(offered: Offered, submit: Submit, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let branches: Vec<SharedString> = offered.branches.into_iter().map(Into::into).collect();
        let current = offered.current.map(SharedString::from);
        let start = cx.new(|cx| {
            let branches = SearchableVec::new(branches);
            let mut start = SelectState::new(branches, None, window, cx).searchable(true);
            if let Some(current) = current {
                start.set_selected_value(&current, window, cx);
            }
            start
        });
        let name =
            cx.new(|cx| InputState::new(window, cx).placeholder("Named by the date and time"));
        let entered = cx.subscribe_in(&name, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.create(window, cx);
            }
        });
        Self {
            start,
            name,
            there: offered.there,
            submit,
            _entered: entered,
        }
    }

    fn create(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_owned();
        let start = self.start.read(cx).selected_value();
        let chosen = Chosen::New(New {
            start: start.map(ToString::to_string),
            name: (!name.is_empty()).then_some(name),
        });
        self.choose(chosen, window, cx);
    }

    fn choose(&self, chosen: Chosen, window: &mut Window, cx: &mut Context<Self>) {
        window.close_dialog(cx);
        (self.submit)(chosen, window, cx);
    }

    fn render_there(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let muted = cx.theme().muted_foreground;
        let rows = self.there.iter().enumerate().map(|(at, (name, folder))| {
            let to = folder.clone();
            h_flex()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name.clone()))
                        .child(
                            div()
                                .truncate()
                                .text_caption()
                                .text_color(muted)
                                .child(folder.display().to_string()),
                        ),
                )
                .child(
                    Button::new(("worktree-open", at))
                        .label("Open")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose(Chosen::There(to.clone()), window, cx);
                        })),
                )
        });
        let rows: Vec<_> = rows.collect();
        (!rows.is_empty()).then(|| {
            v_flex()
                .gap_2()
                .child(label("Or in one that is there"))
                .child(
                    v_flex()
                        .id("worktrees-there")
                        .test_support()
                        .gap_2()
                        .max_h(px(WORKTREES_HEIGHT))
                        .overflow_y_scroll()
                        .children(rows),
                )
        })
    }
}

fn label(text: &'static str) -> impl IntoElement {
    div().font_weight(FontWeight::MEDIUM).child(text)
}

impl Render for NewWorktree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .id("new-worktree")
            .test_support()
            .gap_4()
            .text_sm()
            .child(
                v_flex().gap_1().child(label("Start from")).child(
                    Select::new(&self.start)
                        .id("worktree-start")
                        .placeholder("The branch checked out")
                        .search_placeholder("Search branches"),
                ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(label("Name"))
                    .child(Input::new(&self.name).aria_label("Name"))
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child("Its branch is vortex/ and this name."),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("worktree-cancel")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("worktree-create")
                            .primary()
                            .label("Create")
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
            .children(self.render_there(cx))
    }
}
