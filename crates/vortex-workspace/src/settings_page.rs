//! The settings page, opened from the gear at the activity bar's foot: the
//! settings of the catalog and of each harness, for every project or for the
//! one shown. A change is written at once to the user's settings file or the
//! project's `.vortex/settings.json`, keeping their comments; a text or a
//! number once the user is done with it.

mod allowed;
mod controls;
mod extras;
mod harness;
#[cfg(test)]
mod harness_tests;
mod nav;
mod preview;
mod rows;
#[cfg(test)]
mod tests;
mod themes;
mod undo;

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, SharedString, Subscription,
    TestSupportExt, Window,
    component::{
        ActiveTheme, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        tab::{Tab, TabBar},
        v_flex,
    },
    div,
};
use serde_json::Value;
use vortex_agent::AgentBackend;
use vortex_chat::scale::{BAR_HEIGHT, ScaledButton as _};
use vortex_settings::{BrokenFile, Entry, Layers, Scope};

pub enum SettingsPageEvent {
    /// A setting was written; the window applies it.
    Changed,
    Close,
    /// The settings file of the tab in view, or another one to look into.
    OpenSettingsFile(Scope),
    OpenFile {
        path: PathBuf,
        line: Option<usize>,
    },
    OpenCommitSettings(Scope),
    PairPhone,
    CheckForUpdates,
}

pub struct SettingsPage {
    layers: Layers,
    scope: Scope,
    focus: FocusHandle,
    nav: nav::Nav,
    controls: controls::Controls,
    /// The setting whose last change was not saved, and why.
    refused: Option<(SharedString, SharedString)>,
    /// What the last "Reset" of a whole page took out.
    undo: Option<undo::Undo>,
    /// A page per harness of its own settings.
    harnesses: Vec<harness::HarnessPage>,
    /// The folder whose harness settings apply.
    harness_folder: PathBuf,
    _focus_lost: Subscription,
}

impl EventEmitter<SettingsPageEvent> for SettingsPage {}

impl SettingsPage {
    /// The page for what `layers` read: every project's settings, and the
    /// shown project's if there is one.
    pub fn new(layers: Layers, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // A button that takes itself away, like a reset, would leave the
        // keys with nothing, Escape too.
        let focus_lost = cx.on_focus_lost(window, |this, window, cx| {
            this.focus.focus(window, cx);
        });
        Self {
            layers,
            scope: Scope::Global,
            focus: cx.focus_handle(),
            nav: nav::Nav::new(window, cx),
            controls: controls::Controls::default(),
            refused: None,
            undo: None,
            harnesses: Vec::new(),
            harness_folder: harness::folder(None),
            _focus_lost: focus_lost,
        }
    }

    /// Adds a page of each harness's own settings for `project`, read now.
    pub fn with_harnesses(
        mut self,
        backends: impl IntoIterator<Item = Rc<dyn AgentBackend>>,
        project: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Self {
        self.harness_folder = harness::folder(project);
        self.harnesses = backends
            .into_iter()
            .map(harness::HarnessPage::new)
            .collect();
        for index in 0..self.harnesses.len() {
            self.read_harness(index, cx);
        }
        self
    }

    /// Reads the files again, after they changed elsewhere.
    pub fn reread(&mut self, project: Option<&Path>, cx: &mut Context<Self>) {
        match Layers::read(project, Value::Null) {
            Ok(layers) => self.layers = layers,
            Err(error) => log::error!("the settings Vortex comes with: {error:#}"),
        }
        if !self.layers.has_project() {
            self.scope = Scope::Global;
        }
        cx.notify();
    }

    /// What the tab goes by at `entry`, and the scope that set it.
    fn value(&self, entry: &Entry) -> (Option<&Value>, Option<Scope>) {
        self.layers.value(self.scope, &entry.path())
    }

    /// Sets `entry` at the tab's scope, or takes it out there with `None`.
    /// `false` when it was refused, which the setting's row then says.
    fn save(&mut self, entry: &Entry, value: Option<Value>, cx: &mut Context<Self>) -> bool {
        self.refused = None;
        if value.is_some() && self.value(entry).0 == value.as_ref() {
            cx.notify();
            return true;
        }
        let checked = value
            .as_ref()
            .map_or(Ok(()), |value| crate::config::check(entry.key, value, cx));
        match checked.and_then(|()| self.layers.set(self.scope, &entry.path(), value)) {
            Ok(()) => cx.emit(SettingsPageEvent::Changed),
            Err(error) => self.refuse(entry.key, format!("Not saved: {error:#}")),
        }
        cx.notify();
        self.refused.is_none()
    }

    fn refuse(&mut self, id: impl Into<SharedString>, why: impl Into<SharedString>) {
        self.refused = Some((id.into(), why.into()));
    }

    fn pick_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.scope = scope;
        self.refused = None;
        self.undo = None;
        cx.notify();
    }

    /// Closes the page once what is still being typed is kept.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        cx.emit(SettingsPageEvent::Close);
    }

    /// Puts back what is being typed, else closes the page.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if !self.put_back_typed(window, cx) {
            self.close(cx);
        }
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let scopes = if self.layers.has_project() {
            vec![
                (Scope::Global, "All projects"),
                (Scope::Project, "This project"),
            ]
        } else {
            vec![(Scope::Global, "All projects")]
        };
        let selected = scopes.iter().position(|(scope, _)| *scope == self.scope);
        let tabs = TabBar::new("settings-scopes")
            .segmented()
            .small()
            .selected_index(selected.unwrap_or_default())
            .children(scopes.iter().map(|(_, label)| Tab::new().label(*label)))
            .on_click(cx.listener(move |this, index: &usize, _, cx| {
                if let Some((scope, _)) = scopes.get(*index) {
                    this.keep_typed(cx);
                    this.pick_scope(*scope, cx);
                }
            }));
        let scope = self.scope;
        let file = match scope {
            Scope::Project => "Edit this project's settings.json",
            Scope::Global | Scope::Chat => "Edit in settings.json",
        };
        h_flex()
            .flex_none()
            .h(BAR_HEIGHT)
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(div().text_sm().child("Settings"))
            .child(tabs)
            .child(div().flex_1())
            .child(
                Button::new("settings-open-file")
                    .ghost()
                    .control()
                    .label(file)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SettingsPageEvent::OpenSettingsFile(scope));
                    })),
            )
            .child(
                Button::new("settings-close")
                    .ghost()
                    .control_icon(IconName::Close)
                    .tooltip("Close Settings")
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
    }

    /// A line for each settings file that cannot be used, for as long as it
    /// cannot: with it, everything the user set there seems lost.
    fn render_broken(&self, cx: &Context<Self>) -> Vec<impl IntoElement + use<>> {
        let bands = self.layers.broken().iter().enumerate();
        bands
            .map(|(ix, broken)| {
                let theme = cx.theme();
                let (path, line) = (broken.path.clone(), broken.line);
                h_flex()
                    .id(("settings-broken", ix))
                    .test_support()
                    .aria_label(told(broken))
                    .flex_none()
                    .px_3()
                    .py_1()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.danger.opacity(0.1))
                    .text_sm()
                    .child(div().flex_1().min_w_0().child(told(broken)))
                    .child(
                        Button::new(("settings-broken-open", ix))
                            .outline()
                            .control()
                            .label(line.map_or_else(
                                || "Open File".to_owned(),
                                |line| format!("Open at Line {line}"),
                            ))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                let path = path.clone();
                                cx.emit(SettingsPageEvent::OpenFile { path, line });
                            })),
                    )
            })
            .collect()
    }
}

fn told(broken: &BrokenFile) -> SharedString {
    let path = broken.path.display();
    let what = broken.line.map_or_else(
        || format!("{path} cannot be used: {}.", broken.problem),
        |line| format!("{path} has a mistake on line {line}."),
    );
    format!("{what} The settings in it are not in use.").into()
}

impl Focusable for SettingsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.render_content(window, cx);
        v_flex()
            .id("settings-page")
            .test_support()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.escape(window, cx);
                }
            }))
            .size_full()
            // The dialog's corners do not cut what is drawn in them.
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().background)
            .child(self.render_header(cx))
            .children(self.render_broken(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.render_nav(window, cx))
                    .child(content),
            )
    }
}
