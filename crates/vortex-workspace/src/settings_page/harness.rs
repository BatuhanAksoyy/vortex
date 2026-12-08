//! A page per harness of the harness's own settings, as it reports them:
//! read when the settings open, and each change written to the harness's
//! user settings file, which new sessions go by.

use std::{path::PathBuf, rc::Rc};

use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Entity, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, WeakEntity,
    component::{
        ActiveTheme as _,
        button::Button,
        setting::{NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage},
        v_flex,
    },
    div,
};
use serde_json::Value;
use vortex_agent::{AgentBackend, FieldKind, HarnessField, HarnessSettings};
use vortex_chat::scale::ScaledButton as _;

use super::SettingsPage;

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

    fn title(&self) -> &'static str {
        vortex_chat::agent_title(self.backend.name())
    }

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
        page.state = State::Reading;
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
        page.state = match read {
            Ok(settings) => State::Read(settings),
            Err(error) => State::Failed(format!("{error:#}").into()),
        };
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
            field.value = value.clone().unwrap_or(Value::Null);
        }
        let writing = page
            .backend
            .set_harness_setting(&self.harness_folder, key.to_owned(), value);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let written = cx.background_spawn(writing).await;
            let _ = this.update(cx, |this, cx| {
                this.error = written
                    .err()
                    .map(|error| format!("Not saved: {error:#}").into());
                this.read_harness(index, cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn harness_pages(&self, cx: &Context<Self>) -> Vec<SettingPage> {
        let handle = cx.entity();
        (self.harnesses.iter().enumerate())
            .map(|(index, page)| {
                let title = page.title();
                let group = match &page.state {
                    State::Reading => {
                        SettingGroup::new().item(note(format!("Reading {title}'s settings…")))
                    }
                    State::Failed(error) => SettingGroup::new()
                        .item(note(format!("{title}'s settings cannot be read: {error}")))
                        .item(retry(index, &handle)),
                    State::Read(settings) => SettingGroup::new()
                        .description(format!(
                            "{title}'s own settings, as it reports them. A change goes to \
                             your settings file for {title} and applies to new sessions."
                        ))
                        .items(
                            (settings.fields.iter())
                                .map(|field| item(index, page.backend.name(), field, &handle)),
                        ),
                };
                SettingPage::new(title)
                    .icon(gpui_kit::assets::IconName::Bot)
                    .group(group)
            })
            .collect()
    }
}

fn note(text: String) -> SettingItem {
    let text = SharedString::from(text);
    SettingItem::render(move |_, _, cx| {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text.clone())
            .into_any_element()
    })
}

fn retry(index: usize, handle: &Entity<SettingsPage>) -> SettingItem {
    let handle = handle.downgrade();
    SettingItem::render(move |_, _, _| {
        let handle = handle.clone();
        v_flex()
            .items_start()
            .child(
                Button::new(SharedString::from(format!("harness-retry-{index}")))
                    .outline()
                    .control()
                    .label("Try Again")
                    .on_click(move |_, _, cx| {
                        let _ = handle.update(cx, |page, cx| page.read_harness(index, cx));
                    }),
            )
            .into_any_element()
    })
}

fn item(
    index: usize,
    harness: &str,
    field: &HarnessField,
    handle: &Entity<SettingsPage>,
) -> SettingItem {
    let key: SharedString = field.key.clone().into();
    let control = Control {
        index,
        key: key.clone(),
        handle: handle.clone(),
    };
    let item = match &field.kind {
        FieldKind::Toggle => SettingItem::new(key.clone(), control.toggle()),
        FieldKind::Number => SettingItem::new(key.clone(), control.number()),
        FieldKind::Text => SettingItem::new(key.clone(), control.text()),
        FieldKind::Choice(values) => SettingItem::new(key.clone(), control.choice(values)),
    };
    let item = item
        .keywords([field.key.clone(), harness.to_owned()])
        .disabled(!field.editable());
    let elsewhere = (field.set_elsewhere.as_ref()).map(|file| format!("Set in {file}."));
    let description = match (&field.about, elsewhere) {
        (Some(about), Some(elsewhere)) => Some(format!("{about} {elsewhere}")),
        (about, elsewhere) => about.clone().or(elsewhere),
    };
    match description {
        Some(description) => item.description(description),
        None => item,
    }
}

/// What a field's control reads and writes: setting `key` of harness
/// `index` on the page.
#[derive(Clone)]
struct Control {
    index: usize,
    key: SharedString,
    handle: Entity<SettingsPage>,
}

impl Control {
    fn value(&self, cx: &App) -> Value {
        let page = self.handle.read(cx);
        let field = page
            .harnesses
            .get(self.index)
            .and_then(|page| page.field(&self.key));
        field.map_or(Value::Null, |field| field.value.clone())
    }

    fn save(&self, value: Option<Value>, cx: &mut App) {
        let (index, key) = (self.index, self.key.clone());
        self.handle.update(cx, |page, cx| {
            page.save_harness(index, &key, value, cx);
        });
    }

    /// Set, so taking it out lets the harness's own default apply.
    fn resettable<T>(&self, field: SettingField<T>) -> SettingField<T> {
        let (dirty, reset) = (self.clone(), self.clone());
        field.on_reset(
            move |cx| !dirty.value(cx).is_null(),
            move |_, cx| reset.save(None, cx),
        )
    }

    fn toggle(&self) -> SettingField<bool> {
        let (read, write) = (self.clone(), self.clone());
        self.resettable(SettingField::switch(
            move |cx| read.value(cx) == Value::Bool(true),
            move |on, cx| write.save(Some(Value::Bool(on)), cx),
        ))
    }

    fn number(&self) -> SettingField<f64> {
        let (read, write) = (self.clone(), self.clone());
        self.resettable(SettingField::number_input(
            NumberFieldOptions::default(),
            move |cx| read.value(cx).as_f64().unwrap_or_default(),
            // As text, so a whole number is kept as one: `16`, not `16.0`.
            move |value, cx| {
                let number = serde_json::from_str(&value.to_string()).ok();
                write.save(number, cx);
            },
        ))
    }

    fn text(&self) -> SettingField<SharedString> {
        let (read, write) = (self.clone(), self.clone());
        self.resettable(SettingField::input(
            move |cx| read.shown(cx),
            // Emptied, it is unset: an empty model or instructions would
            // be taken as one.
            move |text: SharedString, cx| {
                let value = (!text.is_empty()).then(|| Value::String(text.into()));
                write.save(value, cx);
            },
        ))
    }

    fn choice(&self, values: &[String]) -> SettingField<SharedString> {
        let (read, write) = (self.clone(), self.clone());
        let options = values
            .iter()
            .map(|value| {
                (
                    SharedString::from(value.clone()),
                    SharedString::from(value.clone()),
                )
            })
            .collect();
        self.resettable(SettingField::dropdown(
            options,
            move |cx| read.shown(cx),
            move |value, cx| write.save(Some(Value::String(value.into())), cx),
        ))
    }

    fn shown(&self, cx: &App) -> SharedString {
        match self.value(cx) {
            Value::String(text) => text.into(),
            _ => SharedString::default(),
        }
    }
}

/// The folder whose settings apply: the project shown, else the home one.
pub(super) fn folder(project: Option<&std::path::Path>) -> PathBuf {
    project
        .map(std::path::Path::to_path_buf)
        .or_else(std::env::home_dir)
        .unwrap_or_else(std::env::temp_dir)
}
