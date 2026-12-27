//! The skills button in the composer strip and the panel it opens: each
//! skill under its source, with its cost and a menu for how it is offered.
//! Drawn like the context panel; the state menu is the mode menu's kind.

mod words;

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Context, Entity, Hsla, SharedString, TestSupportExt, WeakEntity,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        menu::{DropdownMenu, PopupMenuItem},
        popover::Popover,
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_agent::{Skill, SkillLock, SkillState};

use self::words::{from_plugin, lock_reason, source_label, state_label, state_meaning};
use super::{ChatView, StripPanel, composer::option_row};
use crate::{
    agent_state::tokens,
    scale::{ScaledButton as _, ScaledIcon as _, ScaledText as _},
};

const PANEL_WIDTH: f32 = 380.;
const LIST_MAX_HEIGHT: f32 = 360.;
const STATE_MENU_WIDTH: f32 = 260.;

/// What the panel shows, copied out of the view each render.
struct Shown {
    /// The skills that match the search, by source.
    groups: Vec<(String, Vec<Skill>)>,
    count: usize,
    search: Entity<InputState>,
    /// The skill shown in full, and its file where Vortex knows it.
    opened: Option<(String, Option<PathBuf>)>,
    saving: Option<String>,
    error: Option<String>,
    notice: Option<String>,
    loaded: bool,
}

impl ChatView {
    pub(super) fn skills_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let menu = &self.skills.menu;
        let query = self.skills.search.read(cx).value();
        let groups: Vec<(String, Vec<Skill>)> = menu
            .by_source(&query)
            .into_iter()
            .map(|(source, skills)| (source.to_owned(), skills.into_iter().cloned().collect()))
            .collect();
        let shown = Shown {
            opened: self.opened_skill(&groups),
            groups,
            count: menu.count(),
            search: self.skills.search.clone(),
            saving: menu.saving().map(str::to_owned),
            error: menu.error().map(str::to_owned),
            notice: menu.notice().map(str::to_owned),
            loaded: menu.is_loaded(),
        };
        let trigger = Button::new("chat-skills")
            .ghost()
            .control_icon(Icon::new(gpui_kit::assets::IconName::Puzzle))
            .tooltip("Skills");
        let opener = view.clone();
        Popover::new("chat-skills-popover")
            .anchor(Anchor::BottomLeft)
            .trigger(trigger)
            .open(self.is_open(StripPanel::Skills))
            .on_open_change(move |open, window, cx| {
                let _ = opener.update(cx, |view, cx| view.set_skills_open(*open, window, cx));
            })
            .content(move |_, _, cx| panel(&shown, &view, cx))
    }

    fn opened_skill(&self, groups: &[(String, Vec<Skill>)]) -> Option<(String, Option<PathBuf>)> {
        let name = self.skills.opened.as_ref()?;
        let mut skills = groups.iter().flat_map(|(_, skills)| skills);
        let skill = skills.find(|skill| skill.name == *name)?;
        Some((name.clone(), self.backend.skill_file(&self.cwd, skill)))
    }
}

fn panel(shown: &Shown, view: &WeakEntity<ChatView>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let count = shown.count;
    let muted = theme.muted_foreground;
    let groups = shown
        .groups
        .iter()
        .map(|(source, skills)| source_group(source, skills, shown, view, cx));
    v_flex()
        .id("chat-skills-panel")
        .test_support()
        .w(px(PANEL_WIDTH))
        .gap_1()
        .text_sm()
        .child(
            h_flex()
                .justify_between()
                .child("Skills")
                .when(count > 0, |this| {
                    this.child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(count.to_string()),
                    )
                }),
        )
        .children(
            shown
                .error
                .as_deref()
                .map(|text| message("chat-skills-error", text, theme.danger)),
        )
        .children(
            shown
                .notice
                .as_deref()
                .map(|text| message("chat-skills-notice", text, muted)),
        )
        .when(!shown.loaded, |this| {
            this.child(message("chat-skills-loading", "Loading skills…", muted))
        })
        .when(shown.loaded && count == 0, |this| {
            this.child(message("chat-skills-empty", "No skills found.", muted))
        })
        .when(count > 0, |this| {
            this.child(Input::new(&shown.search).small().cleanable(true))
        })
        .when(count > 0 && shown.groups.is_empty(), |this| {
            this.child(message("chat-skills-none", "No skills match", muted))
        })
        .child(
            v_flex()
                .id("chat-skills-list")
                .max_h(px(LIST_MAX_HEIGHT))
                .overflow_y_scroll()
                .gap_1()
                .children(groups),
        )
}

/// A status line, found in tests by its text.
fn message(id: &'static str, text: &str, color: Hsla) -> impl IntoElement + use<> {
    div()
        .id(id)
        .test_support()
        .aria_label(SharedString::from(text.to_owned()))
        .text_caption()
        .text_color(color)
        .child(text.to_owned())
}

fn source_group(
    source: &str,
    skills: &[Skill],
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    v_flex()
        .gap_0p5()
        .child(
            div()
                .id(SharedString::from(format!("skills-source-{source}")))
                .test_support()
                .aria_label(SharedString::from(source_label(source)))
                .px_1()
                .pt_1()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(source_label(source)),
        )
        .children(skills.iter().map(|skill| skill_row(skill, shown, view, cx)))
}

/// The skill's name over its cost and description, and its state; more
/// once clicked.
fn skill_row(
    skill: &Skill,
    shown: &Shown,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let off = skill.state == SkillState::Off;
    let file = match &shown.opened {
        Some((name, file)) if *name == skill.name => Some(file.clone()),
        _ => None,
    };
    let opened = file.is_some();
    let detail = if skill.description.is_empty() {
        format!("{} tokens", tokens(skill.tokens))
    } else {
        format!("{} tokens · {}", tokens(skill.tokens), skill.description)
    };
    let (name, toggled) = (skill.name.clone(), view.clone());
    let words = v_flex()
        .id(SharedString::from(format!("skill-words-{}", skill.name)))
        .test_support()
        .flex_1()
        .min_w_0()
        .cursor_pointer()
        .child(
            div()
                .truncate()
                .when(off, |this| this.text_color(muted))
                .child(skill.display_name.clone()),
        )
        .child(
            div()
                .when(!opened, Styled::truncate)
                .text_caption()
                .text_color(muted)
                .child(detail),
        )
        .on_click(move |_, _, cx| {
            let _ = toggled.update(cx, |view, cx| view.toggle_skill(&name, cx));
        });
    v_flex()
        .id(SharedString::from(format!("skill-{}", skill.name)))
        .test_support()
        .px_1()
        .py_0p5()
        .child(
            h_flex()
                .gap_2()
                .when(opened, Styled::items_start)
                .child(words)
                .children(skill.advertised.then(|| use_button(skill, view)))
                .child(state_control(skill, shown.saving.as_deref(), view, cx)),
        )
        .children(file.map(|file| more(skill, file, view, muted)))
}

fn use_button(skill: &Skill, view: &WeakEntity<ChatView>) -> Button {
    let (view, command) = (view.clone(), skill.display_name.clone());
    Button::new(SharedString::from(format!("skill-use-{}", skill.name)))
        .ghost()
        .small()
        .flex_none()
        .label("Use")
        .tooltip("Write its command in the message box")
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |view, cx| view.use_skill(&command, window, cx));
        })
}

/// What an opened row adds: the skill's file, or for a plugin's how to turn
/// it off, which only its plugin can.
fn more(
    skill: &Skill,
    file: Option<PathBuf>,
    view: &WeakEntity<ChatView>,
    muted: Hsla,
) -> impl IntoElement + use<> {
    let open = file.map(|path| {
        let (view, name) = (view.clone(), path.file_name().unwrap_or_default());
        let label = format!("Open {}", name.to_string_lossy());
        Button::new(SharedString::from(format!("skill-open-{}", skill.name)))
            .outline()
            .small()
            .label(label)
            .on_click(move |_, window, cx| {
                let path = path.clone();
                let _ = view.update(cx, |view, cx| view.open_skill_file(path, window, cx));
            })
    });
    let plugin = (skill.locked_by == Some(SkillLock::Plugin)).then(|| {
        let said = from_plugin(&skill.name);
        div()
            .id(SharedString::from(format!("skill-plugin-{}", skill.name)))
            .test_support()
            .aria_label(SharedString::from(said.clone()))
            .text_caption()
            .text_color(muted)
            .child(said)
    });
    v_flex()
        .pt_1()
        .gap_1()
        .children(open.map(|open| h_flex().child(open)))
        .children(plugin)
}

fn state_control(
    skill: &Skill,
    saving: Option<&str>,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> gpui_kit::AnyElement {
    let muted = cx.theme().muted_foreground;
    if let Some(lock) = skill.locked_by {
        return h_flex()
            .id(SharedString::from(format!("skill-lock-{}", skill.name)))
            .test_support()
            .flex_none()
            .gap_1()
            .px_1()
            .text_caption()
            .text_color(muted)
            .child(Icon::new(gpui_kit::assets::IconName::Lock).in_row())
            .child(state_label(skill.state))
            .tooltip(move |window, cx| Tooltip::new(lock_reason(lock)).build(window, cx))
            .into_any_element();
    }
    let this_saving = saving == Some(skill.name.as_str());
    let (name, current, view) = (skill.name.clone(), skill.state, view.clone());
    Button::new(SharedString::from(format!("skill-state-{}", skill.name)))
        .ghost()
        .small()
        .flex_none()
        .label(if this_saving {
            "Saving…"
        } else {
            state_label(skill.state)
        })
        .when(skill.state == SkillState::Off, |this| {
            this.text_color(muted)
        })
        .disabled(saving.is_some())
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            SkillState::ALL
                .into_iter()
                .fold(menu.min_w(px(STATE_MENU_WIDTH)), |menu, state| {
                    menu.item(state_item(&name, state, state == current, &view))
                })
        })
        .into_any_element()
}

fn state_item(
    name: &str,
    state: SkillState,
    checked: bool,
    view: &WeakEntity<ChatView>,
) -> PopupMenuItem {
    let (view, name) = (view.clone(), name.to_owned());
    let id = SharedString::from(format!("skill-state-{name}-{state:?}"));
    PopupMenuItem::element(move |_, cx| {
        option_row(
            id.clone(),
            state_label(state).into(),
            state_meaning(state).into(),
            cx.theme().muted_foreground,
        )
    })
    .checked(checked)
    .on_click(move |_, _, cx| {
        let _ = view.update(cx, |view, cx| view.set_skill_state(&name, state, cx));
    })
}
