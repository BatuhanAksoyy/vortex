//! Choosing several conversations to delete at once: with a click while the
//! platform's key or Shift is held, or "Select" in a row's menu.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, SharedString, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex,
        notification::Notification,
    },
    div,
};

use super::{ConversationPicker, menu::Held};

impl ConversationPicker {
    /// A click on a row opens it, or while some are chosen, chooses it too.
    pub(super) fn click(
        &mut self,
        held: &Held,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = event.modifiers();
        if keys.shift {
            self.choose_to(held, cx);
        } else if keys.secondary(cx) || !self.chosen.is_empty() {
            self.choose(held, window, cx);
        } else {
            self.pick(held, cx);
        }
    }

    /// Chooses a conversation, or no longer; one that cannot be deleted says
    /// why.
    pub(super) fn choose(&mut self, held: &Held, window: &mut Window, cx: &mut Context<Self>) {
        let id = &held.session.id;
        if let Some(at) = self.chosen.iter().position(|chosen| chosen == id) {
            self.chosen.remove(at);
        } else if let Some(why) = self.kept_from_deleting(held, cx) {
            window.push_notification(Notification::info(why), cx);
        } else {
            self.chosen.push(id.clone());
        }
        cx.notify();
    }

    /// Chooses every one from the last chosen to `held`.
    fn choose_to(&mut self, held: &Held, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let place = |id: &str| shown.iter().position(|held| held.session.id == id);
        let to = place(&held.session.id).unwrap_or_default();
        let from = self.chosen.last().and_then(|last| place(last));
        let from = from.unwrap_or(to);
        for held in &shown[from.min(to)..=from.max(to)] {
            let id = &held.session.id;
            if !self.chosen.contains(id) && self.kept_from_deleting(held, cx).is_none() {
                self.chosen.push(id.clone());
            }
        }
        cx.notify();
    }

    /// The conversations that match the search, as listed.
    fn shown(&self, cx: &App) -> Vec<Held> {
        let words = self.sought(cx);
        let kept = self.kept.iter();
        let kept = kept.filter(|kept| self.matches(&kept.session, Some(&kept.branch), &words));
        let kept = kept.map(|kept| Held {
            session: kept.session.clone(),
            folder: Some(kept.folder.clone()),
        });
        let own = self.sessions.read(cx).sessions().iter();
        let own = own.filter(|session| self.matches(session, None, &words));
        let own = own.map(|session| Held {
            session: session.clone(),
            folder: None,
        });
        kept.chain(own).collect()
    }

    pub(super) fn choose_none(&mut self, cx: &mut Context<Self>) {
        self.chosen.clear();
        cx.notify();
    }

    /// The box a row shows while some are chosen.
    pub(super) fn chosen_box(&self, held: &Held, cx: &App) -> Option<Checkbox> {
        (!self.chosen.is_empty()).then(|| {
            let id = &held.session.id;
            // Without a handler of its own: the row takes the click.
            Checkbox::new(SharedString::from(format!("conversation-chosen-{id}")))
                .checked(self.chosen.contains(id))
                .disabled(self.kept_from_deleting(held, cx).is_some())
        })
    }

    /// How many are chosen, and what can be done with them.
    pub(super) fn chosen_bar(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let theme = cx.theme();
        let count = match self.chosen.len() {
            0 => return None,
            1 => "1 conversation selected".to_owned(),
            count => format!("{count} conversations selected"),
        };
        let bar = h_flex()
            .id("conversations-chosen")
            .test_support()
            .aria_label(SharedString::from(count.clone()))
            .flex_none()
            .gap_2()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(theme.border)
            .child(div().flex_1().child(count))
            .child(
                Button::new("conversations-choose-none")
                    .ghost()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.choose_none(cx))),
            )
            .child(
                Button::new("conversations-delete")
                    .danger()
                    .small()
                    .label("Delete…")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let mut chosen = this.shown(cx);
                        chosen.retain(|held| this.chosen.contains(&held.session.id));
                        this.ask_delete(chosen, window, cx);
                    })),
            );
        Some(bar)
    }
}
