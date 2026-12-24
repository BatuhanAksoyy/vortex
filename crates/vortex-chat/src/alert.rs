//! A question over the window whose answers are buttons. Enter gives the one
//! the keyboard is on, which starts as the one marked as the main.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, FocusHandle, SharedString, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
    },
};

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// An answer to a question; the question goes away as it is given.
#[derive(Clone)]
pub struct Choice {
    id: &'static str,
    label: SharedString,
    /// Where the keyboard starts, so that Enter gives it.
    main: bool,
    danger: bool,
    act: Act,
}

impl Choice {
    pub fn new(
        id: &'static str,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            main: false,
            danger: false,
            act: Rc::new(act),
        }
    }

    /// One that leaves everything as it is.
    #[must_use]
    pub fn cancel(id: &'static str) -> Self {
        Self::new(id, "Cancel", |_, _| {})
    }

    #[must_use]
    pub fn main(self) -> Self {
        Self { main: true, ..self }
    }

    #[must_use]
    pub fn danger(self) -> Self {
        Self {
            danger: true,
            ..self
        }
    }

    fn give(&self, window: &mut Window, cx: &mut App) {
        // Closed first: the answer may ask something in turn.
        window.close_dialog(cx);
        (self.act)(window, cx);
    }

    fn button(&self, focus: &FocusHandle) -> Button {
        let choice = self.clone();
        Button::new(self.id)
            .track_focus(focus)
            .label(self.label.clone())
            .when(self.main, Button::primary)
            .when(self.danger, Button::danger)
            .on_click(move |_, window, cx| choice.give(window, cx))
    }
}

/// Asks `title`, explained by `description`, to be answered with one of
/// `choices`, shown in their order.
pub fn ask(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    choices: Vec<Choice>,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, description) = (title.into(), description.into());
    let choices = choices
        .into_iter()
        .map(|choice| (cx.focus_handle(), choice));
    let choices: Rc<[(FocusHandle, Choice)]> = choices.collect();
    let mut main = choices.iter().filter(|(_, choice)| choice.main);
    let main = main.next().map(|(focus, _)| focus.clone());
    window.open_alert_dialog(cx, move |alert, _, _| {
        let buttons = choices.iter().map(|(focus, choice)| choice.button(focus));
        let given = choices.clone();
        alert
            .title(title.clone())
            .description(description.clone())
            .footer(DialogFooter::new().children(buttons))
            // Enter never reaches a button: the dialog takes it as its own.
            .on_ok(move |_, window, cx| {
                let focused = given.iter().find(|(focus, _)| focus.is_focused(window));
                if let Some((_, choice)) = focused {
                    choice.give(window, cx);
                }
                false
            })
    });
    if let Some(main) = main {
        // Once the dialog took the keyboard and drew the button.
        window.defer(cx, move |window, cx| main.focus(window, cx));
    }
}

/// Asks whether to do `act`, worded as `verb`, which loses something.
pub fn confirm(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    (verb, act): (&'static str, impl Fn(&mut Window, &mut App) + 'static),
    window: &mut Window,
    cx: &mut App,
) {
    let act = Choice::new("ok", verb, act).main().danger();
    let choices = vec![Choice::cancel("cancel"), act];
    ask(title, description, choices, window, cx);
}
