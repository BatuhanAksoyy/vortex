//! The model button in the composer strip and the panel it opens: a search
//! box over the models, so a long list (`OpenCode` offers every provider's)
//! is found by typing a part of a name instead of by scrolling.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, Context, Entity, Focusable as _, SharedString, Subscription, TestSupportExt,
    WeakEntity, Window,
    component::{
        ActiveTheme, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants},
        input::{Input, InputEvent, InputState},
        popover::Popover,
        v_flex,
    },
    div, px,
};
use vortex_agent::{ModelOption, SessionCommand};

use super::{ChatView, StripPanel, composer::option_row};
use crate::scale::{ScaledButton as _, ScaledText as _};

const PANEL_WIDTH: f32 = 300.;
const LIST_MAX_HEIGHT: f32 = 360.;

/// The search box, made when the panel first opens.
pub(super) struct ModelSearch {
    input: Entity<InputState>,
    _changes: Subscription,
}

impl ChatView {
    pub fn set_model(&mut self, id: &str, cx: &mut Context<Self>) {
        self.agent.choose_model(id);
        crate::LastModels::remember(self.backend.name(), id, cx);
        self.send_command(SessionCommand::SetModel(id.to_owned()));
        if self.is_limited() && self.has_limits_by_model() {
            self.end_limit(cx);
        }
        cx.notify();
    }

    pub(super) fn model_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let label = self.agent.model_label()?;
        let selected = self.agent.selected_model().map(|option| option.id.clone());
        let query = self.model_query(cx);
        let options = matching(self.agent.models(), &query);
        let view = cx.entity().downgrade();
        let search = self
            .models
            .search
            .as_ref()
            .map(|search| search.input.clone());
        let trigger = Button::new("chat-model")
            .ghost()
            .control_fitted(
                Icon::new(gpui_kit::assets::IconName::Sparkles),
                label.clone(),
                self.fit.is_compact(),
            )
            .tooltip(self.said_when_compact(&label, "Change model"));
        let opener = view.clone();
        Some(
            Popover::new("chat-model-popover")
                .anchor(Anchor::BottomLeft)
                .trigger(trigger)
                .open(self.is_open(StripPanel::Models))
                .on_open_change(move |open, window, cx| {
                    let _ = opener.update(cx, |view, cx| view.set_models_open(*open, window, cx));
                })
                .content(move |_, _, cx| {
                    panel(&options, selected.as_deref(), search.as_ref(), &view, cx)
                }),
        )
    }

    /// Opens or closes the panel; opening starts from an empty search, with
    /// the cursor in it.
    pub(super) fn set_models_open(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.show_panel(StripPanel::Models, open) {
            let input = self.model_search_input(window, cx);
            input.update(cx, |input, cx| input.set_value("", window, cx));
            let focus = input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn model_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(search) = &self.models.search {
            return search.input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        let changes = cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.pick_first_model(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        self.models.search = Some(ModelSearch {
            input: input.clone(),
            _changes: changes,
        });
        input
    }

    fn model_query(&self, cx: &Context<Self>) -> String {
        self.models
            .search
            .as_ref()
            .map_or_else(String::new, |search| {
                search.input.read(cx).value().to_string()
            })
    }

    /// Enter in the search takes the first model it lists.
    fn pick_first_model(&mut self, cx: &mut Context<Self>) {
        let query = self.model_query(cx);
        let first = matching(self.agent.models(), &query).into_iter().next();
        if let Some(option) = first {
            self.show_panel(StripPanel::Models, false);
            self.set_model(&option.id, cx);
        }
        cx.notify();
    }
}

/// The models whose name, ID or description holds every word of `query`,
/// whatever its case; all of them for an empty one.
fn matching(models: &[ModelOption], query: &str) -> Vec<ModelOption> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    models
        .iter()
        .filter(|option| {
            let text =
                format!("{} {} {}", option.name, option.id, option.description).to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .cloned()
        .collect()
}

fn panel(
    options: &[ModelOption],
    selected: Option<&str>,
    search: Option<&Entity<InputState>>,
    view: &WeakEntity<ChatView>,
    cx: &gpui_kit::App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let rows = options
        .iter()
        .map(|option| model_row(option, selected == Some(option.id.as_str()), view, muted));
    v_flex()
        .id("chat-model-panel")
        .test_support()
        .w(px(PANEL_WIDTH))
        .gap_1()
        .text_sm()
        .children(search.map(|input| Input::new(input).small().cleanable(true)))
        .when(options.is_empty(), |this| {
            this.child(
                div()
                    .id("chat-model-none")
                    .test_support()
                    .aria_label(SharedString::from("No models match"))
                    .text_caption()
                    .text_color(muted)
                    .child("No models match."),
            )
        })
        .child(
            v_flex()
                .id("chat-model-list")
                .max_h(px(LIST_MAX_HEIGHT))
                .overflow_y_scroll()
                .children(rows),
        )
}

fn model_row(
    option: &ModelOption,
    checked: bool,
    view: &WeakEntity<ChatView>,
    muted: gpui_kit::Hsla,
) -> impl IntoElement + use<> {
    let (view, model) = (view.clone(), option.id.clone());
    let id = SharedString::from(format!("chat-model-{model}"));
    div()
        .id(SharedString::from(format!("chat-model-row-{model}")))
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|row| row.bg(muted.opacity(0.15)))
        // At the left, as in the menus for the mode and the effort.
        .child(
            div()
                .flex_none()
                .size_4()
                .when(checked, |slot| slot.child(Icon::new(IconName::Check))),
        )
        .child(div().flex_1().min_w_0().child(option_row(
            id,
            option.name.clone().into(),
            option.description.clone().into(),
            muted,
        )))
        .on_click(move |_, _, cx| {
            let _ = view.update(cx, |view, cx| {
                view.show_panel(StripPanel::Models, false);
                view.set_model(&model, cx);
            });
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, name: &str) -> ModelOption {
        ModelOption {
            fast: false,
            id: id.into(),
            resolved: id.into(),
            name: name.into(),
            description: String::new(),
            efforts: Vec::new(),
        }
    }

    #[test]
    fn every_word_must_match_in_any_case() {
        let models = [
            model("opencode/big-pickle", "OpenCode / Big Pickle"),
            model("zen/deepseek-v4", "Zen / DeepSeek V4"),
        ];
        assert_eq!(matching(&models, "").len(), 2);
        assert_eq!(matching(&models, "PICKLE")[0].id, "opencode/big-pickle");
        assert_eq!(matching(&models, "zen deep")[0].id, "zen/deepseek-v4");
        assert_eq!(matching(&models, "zen pickle").len(), 0);
    }
}
