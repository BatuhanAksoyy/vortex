//! A page per harness of the harness's own settings, as it reports them:
//! read when the settings open, and each change written to the harness's
//! user settings file, which new sessions go by.

use std::{path::PathBuf, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AsyncApp, Context, SharedString, TestSupportExt, WeakEntity,
    component::{ActiveTheme as _, button::Button, v_flex},
    div,
};
use serde_json::Value;
use vortex_agent::{AgentBackend, FieldKind, HarnessField, HarnessSettings, StandingRule};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use super::{
    SettingsPage, SettingsPageEvent,
    rows::{Control, Range, Row, Setting},
};

/// One harness's page.
pub(super) struct HarnessPage {
    backend: Rc<dyn AgentBackend>,
    state: State,
}

enum State {
    Reading,
    Failed(SharedString),
    Read(HarnessSettings),
}

impl HarnessPage {
    pub(super) fn new(backend: Rc<dyn AgentBackend>) -> Self {
        Self {
            backend,
            state: State::Reading,
        }
    }

    pub(super) fn name(&self) -> &'static str {
        self.backend.name()
    }

    fn title(&self) -> &'static str {
        vortex_chat::agent_title(self.backend.name())
    }

    fn allowed(&self) -> &[StandingRule] {
        match &self.state {
            State::Read(settings) => &settings.allowed,
            _ => &[],
        }
    }

    #[cfg(test)]
    pub(super) fn field(&self, key: &str) -> Option<&HarnessField> {
        match &self.state {
            State::Read(settings) => settings.fields.iter().find(|field| field.key == key),
            _ => None,
        }
    }
}

impl SettingsPage {
    /// Reads the settings of harness `index` into its page.
    pub(super) fn read_harness(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(page) = self.harnesses.get_mut(index) else {
            return;
        };
        let reading = page.backend.harness_settings(&self.harness_folder);
        // Read again, the page stays as it is until it knows better.
        if !matches!(page.state, State::Read(_)) {
            page.state = State::Reading;
        }
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let read = cx.background_spawn(reading).await;
            let _ = this.update(cx, |this, cx| this.harness_read(index, read, cx));
        })
        .detach();
        cx.notify();
    }

    fn harness_read(
        &mut self,
        index: usize,
        read: anyhow::Result<HarnessSettings>,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.harnesses.get_mut(index) else {
            return;
        };
        match read {
            Ok(settings) => page.state = State::Read(settings),
            Err(error) => self.harness_failed(index, &error),
        }
        cx.notify();
    }

    /// Writes `key` of harness `index`, or takes it out with `None`, then
    /// reads the settings again to show what the harness made of it.
    pub(super) fn save_harness(
        &mut self,
        index: usize,
        key: &str,
        value: Option<Value>,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.harnesses.get_mut(index) else {
            return;
        };
        if let State::Read(settings) = &mut page.state
            && let Some(field) = settings.fields.iter_mut().find(|field| field.key == key)
        {
            if value.as_ref().unwrap_or(&Value::Null) == &field.value {
                return;
            }
            field.set = value.is_some();
            field.value = value.clone().unwrap_or(Value::Null);
        }
        let writing = page
            .backend
            .set_harness_setting(&self.harness_folder, key.to_owned(), value);
        let id = format!("{}:{key}", page.name());
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let written = cx.background_spawn(writing).await;
            let refused = written.err().map(|error| format!("Not saved: {error:#}"));
            let _ = this.update(cx, |this, cx| {
                this.refused = refused.map(|why| (id.into(), why.into()));
                this.read_harness(index, cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn harness_title(&self, index: usize) -> &'static str {
        self.harnesses.get(index).map_or("", HarnessPage::title)
    }

    pub(super) fn harness_backend(&self, index: usize) -> Option<Rc<dyn AgentBackend>> {
        Some(self.harnesses.get(index)?.backend.clone())
    }

    pub(super) fn harness_failed(&mut self, index: usize, error: &anyhow::Error) {
        if let Some(page) = self.harnesses.get_mut(index) {
            page.state = State::Failed(format!("{error:#}").into());
        }
    }

    /// Harness `index`'s own settings, once read.
    pub(super) fn harness_rows(&self, index: usize) -> Vec<Row> {
        match self.harnesses.get(index).map(|page| (page, &page.state)) {
            Some((page, State::Read(settings))) => {
                let fields = settings.fields.iter();
                fields.map(|field| row(index, page.name(), field)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// What there is to say of harness `index`'s own settings: where they
    /// go, or why there are none.
    pub(super) fn harness_note(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let page = self.harnesses.get(index)?;
        let title = page.title();
        let note = |text: String| {
            div()
                .id("harness-note")
                .test_support()
                .aria_label(SharedString::from(text.clone()))
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        let allowed = Self::render_allowed(index, page.allowed(), cx);
        let below = v_flex().items_start().gap_2().children(allowed);
        Some(
            match &page.state {
                State::Reading => below.child(note(format!("Reading {title}'s settings…"))),
                State::Failed(error) => below
                    .child(note(format!("{title}'s settings cannot be read: {error}")))
                    .child(
                        Button::new(("harness-retry", index))
                            .outline()
                            .control()
                            .label("Try again")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.read_harness(index, cx);
                            })),
                    ),
                State::Read(settings) if !settings.fields.is_empty() => below.child(note(format!(
                    "{title}'s own settings are as it reports them. A change goes to your \
                     settings file for {title} and applies to new sessions."
                ))),
                State::Read(_) => match page.backend.settings_file() {
                    Some(path) => below
                        .child(note(format!(
                            "{title} keeps its other settings in {}.",
                            path.display()
                        )))
                        .child(open_file(path, cx)),
                    None => below.child(note(format!(
                        "{title} is set up in {title} itself; Vortex has nothing more to show."
                    ))),
                },
            }
            .into_any_element(),
        )
    }
}

fn open_file(path: PathBuf, cx: &Context<SettingsPage>) -> impl IntoElement + use<> {
    Button::new("harness-open-file")
        .outline()
        .control()
        .label("Open file")
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(SettingsPageEvent::OpenFile {
                path: path.clone(),
                line: None,
            });
        }))
}

fn row(index: usize, harness: &str, field: &HarnessField) -> Row {
    let key = SharedString::from(field.key.clone());
    let elsewhere = (field.set_elsewhere.as_ref()).map(|file| format!("Set in {file}."));
    let about: Vec<String> = [field.about.clone(), elsewhere]
        .into_iter()
        .flatten()
        .collect();
    Row {
        id: format!("{harness}:{key}").into(),
        setting: Setting::Harness {
            index,
            key: key.clone(),
        },
        title: key,
        about: about.join(" "),
        control: match &field.kind {
            FieldKind::Toggle => Control::Toggle,
            FieldKind::Number => Control::Number(Range {
                min: f64::MIN,
                max: f64::MAX,
                step: 1.,
            }),
            FieldKind::Text => Control::Text,
            FieldKind::Choice(values) => Control::Choice(
                values
                    .iter()
                    .map(|value| (value.clone().into(), value.clone().into()))
                    .collect(),
            ),
        },
        value: field.value.clone(),
        default: None,
        // Set, so taking it out lets the harness's own default apply.
        set_here: field.editable() && field.set,
        editable: field.editable(),
    }
}

/// The folder whose settings apply: the project shown, else the home one.
pub(super) fn folder(project: Option<&std::path::Path>) -> PathBuf {
    project
        .map(std::path::Path::to_path_buf)
        .or_else(std::env::home_dir)
        .unwrap_or_else(std::env::temp_dir)
}
