//! The chats' look, read from the settings and written back when it is
//! changed in a chat.

use gpui_kit::{
    App, Context, Window, component::WindowExt as _, component::notification::Notification,
};
use serde_json::Value;
use vortex_chat::{Brand, ChatItem, ChatLook, ChatSpot, UsageShown};
use vortex_settings::{Scope, Settings, UsageMeter};

use super::Workspace;
use crate::config;

pub fn apply(cx: &mut App) {
    cx.set_global(from_settings(config::settings(cx)));
}

fn from_settings(settings: &Settings) -> ChatLook {
    let chat = &settings.chat;
    let items = |names: &[String]| {
        names
            .iter()
            .filter_map(|name| ChatItem::named(name))
            .collect()
    };
    ChatLook {
        top: items(&chat.toolbar.top),
        bottom_start: items(&chat.toolbar.bottom_start),
        bottom_end: items(&chat.toolbar.bottom_end),
        usage: match chat.usage_meter {
            UsageMeter::Fuller => UsageShown::Fuller,
            UsageMeter::Session => UsageShown::Session,
            UsageMeter::Weekly => UsageShown::Weekly,
            UsageMeter::Both => UsageShown::Both,
        },
        colors: Brand::HARNESSES
            .into_iter()
            .filter_map(|(brand, name)| {
                let color = chat.colors.of(name)?;
                Some((brand, vortex_settings::parse_color(color)?))
            })
            .collect(),
    }
    .complete()
}

/// The settings `look` takes that `kept` does not have yet.
fn changes(kept: &ChatLook, look: &ChatLook) -> Vec<(Vec<&'static str>, Value)> {
    let mut changes = Vec::new();
    for spot in ChatSpot::ALL {
        if kept.items(spot) != look.items(spot) {
            let names = look.items(spot).iter().map(|item| Value::from(item.name()));
            changes.push((vec!["chat", "toolbar", spot.name()], names.collect()));
        }
    }
    if kept.usage != look.usage {
        changes.push((vec!["chat", "usage_meter"], look.usage.name().into()));
    }
    for (brand, name) in Brand::HARNESSES {
        let color = look.color(brand);
        if kept.color(brand) != color {
            let color = color.map_or_else(String::new, |color| format!("#{color:06x}"));
            changes.push((vec!["chat", "colors", name], color.into()));
        }
    }
    changes
}

impl Workspace {
    /// Keeps `look` in the user's settings, for every project.
    pub(super) fn keep_chat_look(
        &mut self,
        look: &ChatLook,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = from_settings(config::settings(cx));
        let changes = changes(&kept, look);
        if changes.is_empty() {
            return;
        }
        let written = vortex_settings::Layers::read(None, Value::Null).and_then(|mut layers| {
            changes
                .into_iter()
                .try_for_each(|(key, value)| layers.set(Scope::Global, &key, Some(value)))
        });
        match written {
            Ok(()) => self.reload_config(window, cx),
            Err(error) => {
                let error = format!("Cannot keep the session's look: {error:#}");
                window.push_notification(Notification::error(error), cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vortex_chat::{Brand, ChatItem, ChatLook, ChatSpot, UsageShown};

    use super::{changes, from_settings};

    #[test]
    fn the_default_settings_give_the_default_look() {
        let settings =
            vortex_settings::load(&vortex_settings::SettingsSources { layers: Vec::new() })
                .unwrap()
                .settings;
        assert_eq!(from_settings(&settings), ChatLook::default());
    }

    #[test]
    fn only_what_changed_is_written() {
        let kept = ChatLook::default();
        let look = ChatLook {
            usage: UsageShown::Both,
            ..kept.moved(ChatItem::Usage, ChatSpot::BottomEnd, None)
        }
        .colored(Brand::OpenCode, Some(0xe5_48_4d));
        let written: Vec<_> = changes(&kept, &look)
            .into_iter()
            .map(|(key, value)| (key.join("."), value))
            .collect();
        assert_eq!(
            written,
            [
                (
                    "chat.toolbar.top".to_owned(),
                    json!(["processes", "account", "new_chat"])
                ),
                (
                    "chat.toolbar.bottom_end".to_owned(),
                    json!(["agents", "tokens", "cache", "context", "usage"])
                ),
                ("chat.usage_meter".to_owned(), json!("both")),
                ("chat.colors.opencode".to_owned(), json!("#e5484d")),
            ]
        );
    }
}
