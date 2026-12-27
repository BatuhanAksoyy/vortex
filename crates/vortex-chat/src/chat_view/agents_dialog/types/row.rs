//! One kind of subagent: its name, what it is for, and the model it runs on.

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, SharedString, TestSupportExt,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        menu::{DropdownMenu, PopupMenuItem},
        v_flex,
    },
    div,
};
use vortex_agent::{AgentType, ModelOption};

use super::super::AgentsDialog;
use crate::scale::ScaledText as _;

const SAME: &str = "Same as the session";

pub(super) fn row(
    kind: &AgentType,
    models: &[ModelOption],
    cx: &Context<AgentsDialog>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let model = model_name(kind.model.as_deref(), models);
    let tools = (!kind.tools.is_empty()).then(|| format!("Tools: {}", kind.tools.join(", ")));
    let said = format!("{}: {model}", kind.name);
    let id = |act: &str| SharedString::from(format!("chat-agent-type-{act}-{}", kind.name));
    let name = kind.name.clone();
    let use_it = Button::new(id("use"))
        .ghost()
        .small()
        .label("Use")
        .tooltip("Name it in the message box")
        .on_click(cx.listener(move |this, _, window, cx| this.use_type(&name, window, cx)));
    v_flex()
        .id(id("row"))
        .test_support()
        .aria_label(SharedString::from(said))
        .w_full()
        .px_2()
        .py_1()
        .rounded(theme.radius)
        .child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .child(div().flex_1().min_w_0().truncate().child(kind.name.clone()))
                .child(model_control(kind, models, cx))
                .child(use_it),
        )
        .child(
            div()
                .line_clamp(2)
                .text_ellipsis()
                .text_caption()
                .text_color(muted)
                .child(kind.description.clone()),
        )
        .children(tools.map(|tools| {
            div()
                .truncate()
                .text_caption()
                .text_color(muted)
                .child(tools)
        }))
}

/// The model a kind runs on: to pick, beside the file it is written to, or
/// only told for one without a file.
fn model_control(
    kind: &AgentType,
    models: &[ModelOption],
    cx: &Context<AgentsDialog>,
) -> AnyElement {
    let Some(file) = kind.file.clone() else {
        return div()
            .flex_none()
            .px_2()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(model_name(kind.model.as_deref(), models))
            .into_any_element();
    };
    let menu = model_menu(kind, &file, models, cx);
    let open = Button::new(SharedString::from(format!(
        "chat-agent-type-open-{}",
        kind.name
    )))
    .ghost()
    .small()
    .label("Open file")
    .on_click(cx.listener(move |this, _, window, cx| {
        this.open_type(file.clone(), window, cx);
    }));
    h_flex()
        .flex_none()
        .child(menu)
        .child(open)
        .into_any_element()
}

fn model_menu(
    kind: &AgentType,
    file: &Path,
    models: &[ModelOption],
    cx: &Context<AgentsDialog>,
) -> impl IntoElement + use<> {
    let current = kind.model.clone();
    let choices = choices(current.as_deref(), models);
    let (view, file) = (cx.weak_entity(), file.to_path_buf());
    Button::new(SharedString::from(format!(
        "chat-agent-type-model-{}",
        kind.name
    )))
    .ghost()
    .small()
    .dropdown_caret(true)
    .label(model_name(current.as_deref(), models))
    .tooltip("The model it runs on")
    .dropdown_menu(move |menu, _, _| {
        choices.iter().fold(menu, |menu, (id, name)| {
            let (view, file, id) = (view.clone(), file.clone(), id.clone());
            let checked = id == current;
            let item = PopupMenuItem::new(name.clone()).checked(checked);
            menu.item(item.on_click(move |_, _, cx: &mut App| {
                let (file, id) = (file.clone(), id.clone());
                let _ = view.update(cx, |this, cx| this.run_type_on(file, id, cx));
            }))
        })
    })
}

/// The models a kind can run on: the chat's, the ones the agent offers by a
/// plain name, and the one it has when that is another.
fn choices(current: Option<&str>, models: &[ModelOption]) -> Vec<(Option<String>, String)> {
    let plain = |id: &str| id != "default" && !id.contains('[');
    let offered = models.iter().filter(|model| plain(&model.id));
    let offered = offered.map(|model| (Some(model.id.clone()), model.name.clone()));
    let mut choices: Vec<_> = [(None, SAME.to_owned())]
        .into_iter()
        .chain(offered)
        .collect();
    if let Some(id) = current
        && choices
            .iter()
            .all(|(other, _)| other.as_deref() != Some(id))
    {
        choices.push((Some(id.to_owned()), id.to_owned()));
    }
    choices
}

fn model_name(id: Option<&str>, models: &[ModelOption]) -> String {
    let Some(id) = id else {
        return SAME.to_owned();
    };
    let named = models.iter().find(|model| model.id == id);
    named.map_or_else(|| id.to_owned(), |model| model.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_of_ones_own_stays_among_the_choices() {
        let model = |id: &str, name: &str| ModelOption {
            fast: false,
            id: id.into(),
            resolved: id.into(),
            name: name.into(),
            description: String::new(),
            efforts: Vec::new(),
        };
        let models = [
            model("default", "Default"),
            model("haiku", "Haiku"),
            model("sonnet[1m]", "Sonnet"),
        ];
        let names = |current| {
            let choices = choices(current, &models).into_iter();
            choices.map(|(_, name)| name).collect::<Vec<_>>()
        };
        assert_eq!(names(None), [SAME, "Haiku"]);
        assert_eq!(names(Some("haiku")), [SAME, "Haiku"]);
        assert_eq!(
            names(Some("claude-opus-5")),
            [SAME, "Haiku", "claude-opus-5"]
        );
        assert_eq!(model_name(Some("haiku"), &models), "Haiku");
    }
}
