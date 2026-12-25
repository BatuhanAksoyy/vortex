//! What each page lists: a row per setting, with what it is called and does,
//! what it is now and whether the tab in view set it.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, ThemeMode,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use serde_json::Value;
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};
use vortex_settings::{CATALOG, Entry, Kind, Scope};

use super::{SettingsPage, nav::Page};

/// Which setting a row changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    /// One of the catalog, by its key.
    Vortex(&'static str),
    /// A harness's own.
    Harness { index: usize, key: SharedString },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Clone, Debug)]
pub(super) enum Control {
    Toggle,
    Number(Range),
    Text,
    Font,
    /// A color as text, with some to pick beside it.
    Color,
    /// Each value with its label.
    Choice(Vec<(SharedString, SharedString)>),
    Theme(ThemeMode),
}

pub(super) struct Row {
    pub id: SharedString,
    pub setting: Setting,
    pub title: SharedString,
    pub about: String,
    pub control: Control,
    pub value: Value,
    /// What it is with nothing set, for a setting that says.
    pub default: Option<Value>,
    /// Set at the tab's scope, so a reset there has something to take out.
    pub set_here: bool,
    pub editable: bool,
}

impl Row {
    /// Whether it is about `query`, which is in lower case.
    pub(super) fn matches(&self, query: &str) -> bool {
        [self.id.as_ref(), self.title.as_ref(), self.about.as_str()]
            .iter()
            .any(|text| text.to_lowercase().contains(query))
    }

    /// `value` in words.
    fn worded(&self, value: &Value) -> String {
        let text = as_text(value);
        match &self.control {
            Control::Toggle => if value == &Value::Bool(true) {
                "on"
            } else {
                "off"
            }
            .to_owned(),
            Control::Choice(options) => options
                .iter()
                .find(|(value, _)| value.as_ref() == text)
                .map_or(text, |(_, label)| label.to_string()),
            _ => text,
        }
    }

    /// The default in words; `None` when there is nothing to say.
    fn default_worded(&self) -> Option<String> {
        let default = self.default.as_ref()?;
        Some(self.worded(default)).filter(|text| !text.is_empty())
    }
}

/// `value` as a text box shows it.
pub(super) fn as_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The harness a setting of the catalog is about, on whose page it is.
fn harness_of(key: &str) -> Option<&'static str> {
    Some(match key {
        "agents.claude_path"
        | "agents.claude_in_chrome"
        | "agents.claude_subagent_model"
        | "chat.colors.claude" => "claude",
        "agents.codex_path" | "chat.colors.codex" => "codex",
        "agents.opencode_path" | "chat.colors.opencode" => "opencode",
        "agents.antigravity_path" | "chat.colors.antigravity" => "antigravity",
        _ => return None,
    })
}

impl SettingsPage {
    pub(super) fn rows(&self, page: Page, cx: &App) -> Vec<Row> {
        match page {
            Page::Section(section) => self
                .entries()
                .filter(|entry| entry.section == section && self.home_of(entry).is_none())
                .map(|entry| self.row(entry, cx))
                .collect(),
            Page::Harness(index) => self
                .entries()
                .filter(|entry| self.home_of(entry) == Some(index))
                .map(|entry| self.row(entry, cx))
                .chain(self.harness_rows(index))
                .collect(),
        }
    }

    /// The settings the tab offers. A project's file has no say in some, so
    /// its tab has no switch that would do nothing.
    fn entries(&self) -> impl Iterator<Item = &'static Entry> + use<> {
        let global = self.scope == Scope::Global;
        CATALOG
            .iter()
            .filter(move |entry| global || !crate::config::USERS_ALONE.contains(&entry.key))
    }

    /// The harness page `entry` is on; its section's without one.
    fn home_of(&self, entry: &Entry) -> Option<usize> {
        let harness = harness_of(entry.key)?;
        self.harnesses.iter().position(|it| it.name() == harness)
    }

    pub(super) fn row(&self, entry: &'static Entry, cx: &App) -> Row {
        let (value, set) = self.value(entry);
        let value = value.cloned().unwrap_or_default();
        let set_here = set == Some(self.scope);
        let source = match set {
            None => None,
            Some(_) if set_here => None,
            Some(Scope::Global) => Some("From your settings for all projects."),
            Some(_) => Some("From this project."),
        };
        let running = running(entry, cx);
        let about = [Some(entry.description), source, running.as_deref()];
        let about: Vec<&str> = about
            .into_iter()
            .flatten()
            .filter(|it| !it.is_empty())
            .collect();
        Row {
            id: entry.key.into(),
            setting: Setting::Vortex(entry.key),
            title: entry.title.into(),
            about: about.join(" "),
            control: control(entry),
            value,
            default: self.layers.default_of(&entry.path()).cloned(),
            set_here,
            editable: true,
        }
    }

    /// Changes `setting`, or takes it out with `None`; `false` when that was
    /// refused.
    pub(super) fn change(
        &mut self,
        setting: &Setting,
        value: Option<Value>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.undo = None;
        match setting {
            Setting::Vortex(key) => {
                let Some(entry) = vortex_settings::find(key) else {
                    return false;
                };
                self.save(entry, value, cx)
            }
            Setting::Harness { index, key } => {
                self.refused = None;
                self.save_harness(*index, key, value, cx);
                true
            }
        }
    }

    pub(super) fn render_row(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let control = self.render_control(row, window, cx);
        let under = matches!(row.control, Control::Theme(_));
        let theme = cx.theme();
        let refused = self.refused.as_ref().filter(|(id, _)| *id == row.id);
        let default = row.set_here.then(|| row.default_worded()).flatten();
        let about = match (refused, default) {
            (Some((_, why)), _) => why.to_string(),
            (None, Some(default)) => format!("{} Default: {default}.", row.about)
                .trim()
                .to_owned(),
            (None, None) => row.about.clone(),
        };
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().text_sm().child(row.title.clone()))
            .when(!about.is_empty(), |text| {
                text.child(
                    div()
                        .id(SharedString::from(format!("setting-about-{}", row.id)))
                        .test_support()
                        .aria_label(SharedString::from(about.clone()))
                        .text_caption()
                        .text_color(if refused.is_some() {
                            theme.danger
                        } else {
                            theme.muted_foreground
                        })
                        .child(about),
                )
            });
        let line = h_flex()
            .gap_3()
            .child(text)
            .children(row.set_here.then(|| reset_one(row, cx)));
        v_flex()
            .id(SharedString::from(format!("setting-{}", row.id)))
            .test_support()
            .py_2()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .when(!row.editable, |it| it.opacity(0.5))
            .map(|it| {
                if under {
                    it.child(line).child(control)
                } else {
                    it.child(line.child(control))
                }
            })
            .into_any_element()
    }
}

/// Takes one setting out of the tab's scope.
fn reset_one(row: &Row, cx: &Context<SettingsPage>) -> impl IntoElement + use<> {
    let setting = row.setting.clone();
    let tip = row
        .default_worded()
        .map_or_else(|| "Reset".to_owned(), |to| format!("Reset to {to}"));
    Button::new(SharedString::from(format!("setting-reset-{}", row.id)))
        .ghost()
        .control_icon(Lucide::Undo2)
        .tooltip(tip)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.change(&setting, None, cx);
        }))
}

fn control(entry: &Entry) -> Control {
    match entry.kind {
        Kind::Toggle => Control::Toggle,
        Kind::Number { min, max, step } => Control::Number(Range { min, max, step }),
        Kind::Text => text_control(entry.key),
        Kind::Choice(options) => Control::Choice(
            options
                .iter()
                .map(|(value, label)| ((*value).into(), (*label).into()))
                .collect(),
        ),
        Kind::Theme => Control::Theme(if entry.key == "theme.light" {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        }),
    }
}

/// How a text is set: a font from those there are, a color with some to pick.
fn text_control(key: &str) -> Control {
    if key.ends_with("font_family") {
        Control::Font
    } else if key.starts_with("chat.colors.") {
        Control::Color
    } else {
        Control::Text
    }
}

/// For a CLI's program, which one runs now, so a path found on its own
/// shows though the field is empty.
fn running(entry: &Entry, cx: &App) -> Option<String> {
    let programs = crate::programs::programs(cx);
    let program = match entry.key {
        "agents.claude_path" => programs.claude,
        "agents.codex_path" => programs.codex,
        "agents.opencode_path" => programs.opencode,
        "agents.antigravity_path" => programs.antigravity,
        _ => return None,
    };
    let path = program.path();
    Some(if !path.is_absolute() {
        "Not found: install it or choose its path.".to_owned()
    } else if path.is_file() {
        format!("Runs {}.", path.display())
    } else {
        format!("Not found: {}.", path.display())
    })
}
