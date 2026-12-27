//! The page's form: a tab for each scope, then one row per setting, each
//! with the scope its value comes from and, where the tab sets it, a way
//! back to the value below.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, SharedString, TestSupportExt, Window,
    component::{
        ActiveTheme, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, Textarea},
        select::Select,
        switch::Switch,
        tab::{Tab, TabBar},
        v_flex,
    },
    div, px,
};
use serde_json::Value;
use vortex_chat::scale::ScaledText as _;
use vortex_settings::Scope;

use super::{
    CONVENTIONAL, CommitSettingsPage, DIRECTIVES, ENABLED, FORBID, Field, MODEL, PUSH, REQUIRE,
    REVIEW, SUBJECT_MAX, TRIGGER,
};

/// Room for a number.
const LIMIT_WIDTH: f32 = 80.;

fn scope_title(scope: Scope) -> &'static str {
    match scope {
        Scope::Chat => "This session",
        Scope::Project => "This project",
        Scope::Global => "All projects",
    }
}

fn scope_note(scope: Scope) -> &'static str {
    match scope {
        Scope::Chat => "Kept with this session, over the project's settings.",
        Scope::Project => "Saved in the project's .vortex/settings.json, over yours.",
        Scope::Global => "Saved in ~/.config/vortex/settings.json, for every project.",
    }
}

impl CommitSettingsPage {
    /// A setting: its label, where its value comes from, and its control.
    fn row(&self, field: &'static Field, control: Placed, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let source = self.source(field);
        let here = source == Some(self.scope);
        let from: SharedString = match source {
            Some(_) if here => "Set here".into(),
            Some(scope) => format!("From {}", scope_title(scope).to_lowercase()).into(),
            None => "Default".into(),
        };
        let reset = here.then(|| {
            Button::new(SharedString::from(format!(
                "commit-settings-reset-{}",
                field.name
            )))
            .ghost()
            .xsmall()
            .label("Reset")
            .tooltip("Use the value from below again")
            .on_click(cx.listener(move |this, _, window, cx| this.save(field, None, window, cx)))
        });
        let [label, about] = field.words();
        let (beside, under) = match control {
            Placed::Beside(control) => (Some(control), None),
            Placed::Under(control) => (None, Some(control)),
        };
        let about = (!about.is_empty()).then(|| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(about)
        });
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(from),
                    )
                    .children(reset)
                    .children(beside),
            )
            .children(about)
            .children(under)
            .into_any_element()
    }

    fn switch(&self, field: &'static Field, cx: &Context<Self>) -> Placed {
        let id = SharedString::from(format!("commit-settings-{}", field.name));
        let switch = Switch::new(id)
            .checked(self.flag(field))
            .on_click(cx.listener(move |this, checked: &bool, window, cx| {
                this.save(field, Some(Value::Bool(*checked)), window, cx);
            }));
        Placed::Beside(switch.into_any_element())
    }

    fn render_scopes(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let scopes = self.scopes();
        let picked = scopes.iter().position(|scope| *scope == self.scope);
        let tabs: Vec<Tab> = (scopes.iter())
            .map(|scope| Tab::new().label(scope_title(*scope)))
            .collect();
        TabBar::new("commit-settings-scopes")
            .segmented()
            .small()
            .when_some(picked, TabBar::selected_index)
            .on_click(cx.listener(move |this, at: &usize, window, cx| {
                if let Some(scope) = scopes.get(*at) {
                    this.pick_scope(*scope, window, cx);
                }
            }))
            .children(tabs)
    }

    fn render_committing(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let writer = h_flex()
            .gap_2()
            .child(
                div()
                    .w_1_3()
                    .child(Select::new(&self.controls.agent).id("commit-settings-agent")),
            )
            .child(
                div()
                    .flex_1()
                    .child(Select::new(&self.controls.model).id("commit-settings-model")),
            );
        section("Committing", cx)
            .child(self.row(&ENABLED, self.switch(&ENABLED, cx), cx))
            .child(self.row(
                &TRIGGER,
                under(Select::new(&self.controls.trigger).id("commit-settings-trigger")),
                cx,
            ))
            .child(self.row(&REVIEW, self.switch(&REVIEW, cx), cx))
            .child(self.row(
                &PUSH,
                under(Select::new(&self.controls.push).id("commit-settings-push")),
                cx,
            ))
            .child(self.row(&MODEL, under(writer), cx))
    }

    fn render_message(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let lines = |field: &'static Field, input| {
            let [label, _] = field.words();
            self.row(field, under(Textarea::new(input).aria_label(label)), cx)
        };
        let [limit, _] = SUBJECT_MAX.words();
        let limit = Input::new(&self.controls.subject_max).aria_label(limit);
        let limit = Placed::Beside(div().w(px(LIMIT_WIDTH)).child(limit).into_any_element());
        section("Message", cx)
            .child(self.render_tried(cx))
            .child(lines(&DIRECTIVES, &self.controls.directives))
            .child(lines(&REQUIRE, &self.controls.require))
            .child(lines(&FORBID, &self.controls.forbid))
            .child(self.row(&SUBJECT_MAX, limit, cx))
            .child(self.row(&CONVENTIONAL, self.switch(&CONVENTIONAL, cx), cx))
    }
}

/// Where a setting's control goes: a small one on the line of its name.
enum Placed {
    Beside(AnyElement),
    Under(AnyElement),
}

fn under(control: impl IntoElement) -> Placed {
    Placed::Under(control.into_any_element())
}

impl CommitSettingsPage {
    /// A message to type, and what the rules below make of it.
    fn render_tried(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let message = self.controls.tried.read(cx).value();
        let (said, color) = match self.tried(&message) {
            Ok(cleaned) if cleaned == message.trim() => {
                ("This message passes.".to_owned(), theme.success)
            }
            Ok(cleaned) => (format!("Committed as: {cleaned}"), theme.success),
            Err(problems) => (problems, theme.danger),
        };
        let said = SharedString::from(said);
        v_flex()
            .gap_1()
            .child(div().font_weight(FontWeight::MEDIUM).child("Try a message"))
            .child(Textarea::new(&self.controls.tried).aria_label("Try a message"))
            .child(
                div()
                    .id("commit-settings-tried")
                    .test_support()
                    .aria_label(said.clone())
                    .text_caption()
                    .text_color(color)
                    .child(said),
            )
    }
}

fn section(title: &'static str, cx: &Context<CommitSettingsPage>) -> gpui_kit::Div {
    v_flex().gap_3().child(
        div()
            .text_caption()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(title),
    )
}

impl Render for CommitSettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let error = self.error.clone().map(|error| {
            div()
                .id("commit-settings-error")
                .test_support()
                .text_caption()
                .text_color(theme.danger)
                .child(error)
        });
        v_flex()
            .id("commit-settings")
            .test_support()
            .gap_5()
            .child(
                v_flex().gap_2().child(self.render_scopes(cx)).child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(scope_note(self.scope)),
                ),
            )
            .children(error)
            .child(self.render_committing(cx))
            .child(self.render_message(cx))
    }
}
