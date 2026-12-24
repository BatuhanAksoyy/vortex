//! What changes a setting: a switch, a menu or a card at once; a text or a
//! number once the user is done with it, on Enter or on leaving its box, so
//! nothing half typed takes effect.

use std::collections::HashMap;

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Context, Entity, Focusable as _, Hsla, SharedString, Subscription,
    TestSupportExt, Window,
    component::{
        ActiveTheme, Disableable as _, IndexPath, Sizable as _,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState, NumberInput, NumberInputEvent, StepAction},
        menu::{DropdownMenu as _, PopupMenuItem},
        select::{SearchableVec, Select, SelectEvent, SelectState},
        switch::Switch,
        tooltip::Tooltip,
    },
    div, px, rgb,
};
use serde_json::Value;
use vortex_chat::scale::ScaledButton as _;

use super::{
    SettingsPage,
    rows::{Control, Range, Row, Setting, as_text},
    themes,
};

const TEXT_WIDTH: f32 = 260.;
const NUMBER_WIDTH: f32 = 120.;
/// What the list of fonts calls the one an empty setting stands for.
const OWN_FONT: &str = "The system's own";

type Fonts = SelectState<SearchableVec<SharedString>>;

/// The boxes and lists made so far, by the setting's id.
#[derive(Default)]
pub(super) struct Controls {
    typed: HashMap<SharedString, Typed>,
    fonts: HashMap<SharedString, FontPicker>,
}

struct Typed {
    input: Entity<InputState>,
    setting: Setting,
    range: Option<Range>,
    /// What the box held when it last agreed with the setting.
    shown: String,
    _events: Vec<Subscription>,
}

/// A text that is no number, in a number's box.
struct NotANumber;

impl Typed {
    /// What `text` in the box sets, `None` to unset it.
    fn value_of(&self, text: &str) -> Result<Option<Value>, NotANumber> {
        if self.range.is_some() {
            // As text, so a whole number is kept as one: `16`, not `16.0`.
            return match serde_json::from_str(text) {
                Ok(Value::Number(number)) => Ok(Some(Value::Number(number))),
                _ => Err(NotANumber),
            };
        }
        // Emptied, a harness's setting is unset: an empty model would be
        // taken as one.
        let unset = text.is_empty() && matches!(self.setting, Setting::Harness { .. });
        Ok((!unset).then(|| Value::String(text.to_owned())))
    }
}

struct FontPicker {
    select: Entity<Fonts>,
    shown: String,
    _picked: Subscription,
}

impl SettingsPage {
    pub(super) fn render_control(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &row.control {
            Control::Toggle => switch(row, cx),
            Control::Choice(options) => menu(row, options, cx),
            Control::Theme(mode) => themes::cards(row, *mode, cx),
            Control::Font => {
                let select = self.fonts(row, window, cx);
                let select = Select::new(&select)
                    .small()
                    .accessibility_label(row.title.clone());
                div().w(px(TEXT_WIDTH)).child(select).into_any_element()
            }
            Control::Number(range) => {
                let input = self.typed(row, Some(*range), window, cx);
                let input = NumberInput::new(&input)
                    .small()
                    .disabled(!row.editable)
                    .accessibility_label(row.title.clone());
                boxed(row, NUMBER_WIDTH).child(input).into_any_element()
            }
            Control::Text => self.text_box(row, window, cx),
            Control::Color => {
                let field = self.text_box(row, window, cx);
                h_flex()
                    .gap_2()
                    .child(swatches(row, cx))
                    .child(field)
                    .into_any_element()
            }
        }
    }

    fn text_box(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let input = self.typed(row, None, window, cx);
        let input = Input::new(&input)
            .small()
            .disabled(!row.editable)
            .aria_label(row.title.clone());
        let width = if matches!(row.control, Control::Color) {
            NUMBER_WIDTH
        } else {
            TEXT_WIDTH
        };
        boxed(row, width).child(input).into_any_element()
    }

    /// The box of `row`, holding what the setting is now unless the user is
    /// typing in it.
    fn typed(
        &mut self,
        row: &Row,
        range: Option<Range>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let now = as_text(&row.value);
        if let Some(typed) = self.controls.typed.get_mut(&row.id) {
            let typing = typed.input.read(cx).focus_handle(cx).is_focused(window);
            if typed.shown != now && !typing {
                typed.shown.clone_from(&now);
                typed
                    .input
                    .update(cx, |input, cx| input.set_value(now, window, cx));
            }
            return typed.input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(now.clone()));
        let (id, stepped) = (row.id.clone(), row.id.clone());
        let events = vec![
            cx.subscribe_in(&input, window, move |this, _, event, _, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    this.keep(&id, cx);
                }
            }),
            cx.subscribe_in(&input, window, move |this, _, event, window, cx| {
                let NumberInputEvent::Step(action) = event;
                this.step(&stepped, *action, window, cx);
            }),
        ];
        let typed = Typed {
            input: input.clone(),
            setting: row.setting.clone(),
            range,
            shown: now,
            _events: events,
        };
        self.controls.typed.insert(row.id.clone(), typed);
        input
    }

    /// Saves what the box of `id` holds. A refused text stays, for the user
    /// to put right.
    fn keep(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        let Some(typed) = self.controls.typed.get(id) else {
            return;
        };
        let text = typed.input.read(cx).value().trim().to_owned();
        if text == typed.shown {
            if self.refused.take_if(|(refused, _)| refused == id).is_some() {
                cx.notify();
            }
            return;
        }
        let Ok(value) = typed.value_of(&text) else {
            let why = format!("Not saved: \"{text}\" is not a number.");
            self.refuse(id.clone(), why);
            cx.notify();
            return;
        };
        let setting = typed.setting.clone();
        if self.change(&setting, value, cx)
            && let Some(typed) = self.controls.typed.get_mut(id)
        {
            typed.shown = text;
        }
    }

    fn step(
        &mut self,
        id: &SharedString,
        action: StepAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(typed) = self.controls.typed.get(id) else {
            return;
        };
        let Some(range) = typed.range else {
            return;
        };
        let now = typed.input.read(cx).value().trim().parse::<f64>();
        let by = match action {
            StepAction::Increment => range.step,
            StepAction::Decrement => -range.step,
        };
        let next = (now.unwrap_or(range.min) + by).clamp(range.min, range.max);
        typed.input.update(cx, |input, cx| {
            input.set_value(next.to_string(), window, cx);
        });
        self.keep(id, cx);
    }

    /// Saves every box left with something typed, before the page goes.
    pub fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<SharedString> = self.controls.typed.keys().cloned().collect();
        for id in ids {
            self.keep(&id, cx);
        }
    }

    /// Puts back the setting in the box being typed in; `false` when none
    /// was changed.
    pub(super) fn put_back_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typing = self.controls.typed.iter().find(|(_, typed)| {
            let input = typed.input.read(cx);
            input.focus_handle(cx).is_focused(window) && input.value().trim() != typed.shown
        });
        let Some((_, typed)) = typing else {
            return false;
        };
        let shown = typed.shown.clone();
        typed
            .input
            .update(cx, |input, cx| input.set_value(shown, window, cx));
        self.refused = None;
        cx.notify();
        true
    }

    /// The fonts on this computer, the picked one shown.
    fn fonts(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> Entity<Fonts> {
        let now = as_text(&row.value);
        if let Some(picker) = self.controls.fonts.get_mut(&row.id) {
            if picker.shown != now {
                picker.shown.clone_from(&now);
                let name = shown_font(&now);
                let select = &picker.select;
                select.update(cx, |it, cx| it.set_selected_value(&name, window, cx));
            }
            return picker.select.clone();
        }
        let mut names: Vec<SharedString> = vec![OWN_FONT.into()];
        // Names with a leading dot are the system's private ones.
        let installed = cx.text_system().all_font_names().into_iter();
        names.extend(installed.filter(|it| !it.starts_with('.')).map(Into::into));
        let name = shown_font(&now);
        if !names.contains(&name) {
            names.push(name.clone());
        }
        let at = names.iter().position(|it| *it == name).unwrap_or_default();
        let select = cx.new(|cx| {
            let at = Some(IndexPath::default().row(at));
            SelectState::new(SearchableVec::new(names), at, window, cx).searchable(true)
        });
        let setting = row.setting.clone();
        let picked = cx.subscribe_in(&select, window, move |this, _, event, _, cx| {
            if let SelectEvent::Confirm(Some(name)) = event {
                let name: &SharedString = name;
                let value = Some(name.to_string()).filter(|name| name != OWN_FONT);
                let value = Value::String(value.unwrap_or_default());
                this.change(&setting, Some(value), cx);
            }
        });
        let fonts = FontPicker {
            select: select.clone(),
            shown: now,
            _picked: picked,
        };
        self.controls.fonts.insert(row.id.clone(), fonts);
        select
    }
}

/// What holds the box of `row`.
fn boxed(row: &Row, width: f32) -> impl ParentElement + IntoElement + use<> {
    div()
        .id(SharedString::from(format!("setting-box-{}", row.id)))
        .test_support()
        .w(px(width))
}

fn shown_font(name: &str) -> SharedString {
    if name.is_empty() {
        OWN_FONT.into()
    } else {
        name.to_owned().into()
    }
}

fn switch(row: &Row, cx: &Context<SettingsPage>) -> AnyElement {
    let setting = row.setting.clone();
    Switch::new(SharedString::from(format!("setting-switch-{}", row.id)))
        .checked(row.value == Value::Bool(true))
        .disabled(!row.editable)
        .accessibility_label(row.title.clone())
        .on_click(cx.listener(move |this, on: &bool, _, cx| {
            this.change(&setting, Some(Value::Bool(*on)), cx);
        }))
        .into_any_element()
}

fn menu(
    row: &Row,
    options: &[(SharedString, SharedString)],
    cx: &Context<SettingsPage>,
) -> AnyElement {
    let now = as_text(&row.value);
    let label = options
        .iter()
        .find(|(value, _)| value.as_ref() == now)
        .map_or_else(|| now.clone().into(), |(_, label)| label.clone());
    let (options, setting) = (options.to_vec(), row.setting.clone());
    let page = cx.entity().downgrade();
    Button::new(SharedString::from(format!("setting-choice-{}", row.id)))
        .outline()
        .control()
        .label(label.clone())
        .accessibility_label(format!("{}: {label}", row.title))
        .dropdown_caret(true)
        .disabled(!row.editable)
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            options.iter().fold(menu, |menu, (value, label)| {
                let item = PopupMenuItem::new(label.clone()).checked(value.as_ref() == now);
                let (page, setting, value) = (page.clone(), setting.clone(), value.clone());
                menu.item(item.on_click(move |_, _, cx| {
                    let value = Some(Value::String(value.to_string()));
                    let _ = page.update(cx, |page, cx| page.change(&setting, value, cx));
                }))
            })
        })
        .into_any_element()
}

/// The harness's color as it is, or some to give it.
fn swatches(row: &Row, cx: &Context<SettingsPage>) -> AnyElement {
    let now = as_text(&row.value);
    let theme = cx.theme();
    let swatches = vortex_chat::HARNESS_COLORS.iter().map(|(color, name)| {
        let written = format!("#{color:06x}");
        let shown: Hsla = rgb(*color).into();
        let (setting, chosen) = (row.setting.clone(), written == now.to_lowercase());
        div()
            .id(SharedString::from(format!("{}-{name}", row.id)))
            .test_support()
            .aria_label(*name)
            .size(px(16.))
            .rounded_full()
            .bg(shown)
            .border_2()
            .border_color(if chosen {
                theme.foreground
            } else {
                theme.border
            })
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new(*name).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change(&setting, Some(Value::String(written.clone())), cx);
            }))
    });
    h_flex().gap_1().children(swatches).into_any_element()
}
