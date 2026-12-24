//! Agents reading and changing the keyboard shortcuts, as settings named
//! `keybindings.<command>`, and what they are told of Vortex itself.

use std::fmt::Write as _;

use gpui_kit::App;
use serde_json::Value;
use vortex_bridge::Reply;
use vortex_keymap::{Keymap, Platform};

use crate::{
    commands::{COMMANDS, TEXT_COMMANDS},
    keys,
    shortcuts_page::alone,
};

const PREFIX: &str = "keybindings.";

/// The command `key` is about, when it is one of the shortcuts'.
pub(super) fn command_of(key: &str) -> Option<&str> {
    key.strip_prefix(PREFIX)
}

fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    let texts = TEXT_COMMANDS.iter().map(|it| (it.id, it.label));
    COMMANDS.iter().map(|it| (it.id, it.label)).chain(texts)
}

fn find(command: &str) -> Result<(&'static str, &'static str), Reply> {
    let found = all().find(|(id, _)| *id == command);
    found.ok_or_else(|| Reply::failed(format!("There is no command `{command}`.")))
}

/// The user's file, and the keys with it.
fn read() -> anyhow::Result<(String, Keymap)> {
    let file = vortex_settings::user_keybindings_path();
    let user = file.and_then(|file| std::fs::read_to_string(file).ok());
    let user = user.unwrap_or_default();
    let keymap = vortex_keymap::resolve(Some(&user), Platform::current())?;
    Ok((user, keymap))
}

/// `keys`, as the keymap writes them, as the file does.
fn as_written(keys: &str) -> String {
    let chords = keys::chords(keys);
    let chords: Vec<String> = chords.iter().map(keys::file_text).collect();
    chords.join(" ")
}

fn now(id: &str, keymap: &Keymap, cx: &App) -> String {
    let keys = keys::keys_of(id, keymap, cx);
    if keys.is_empty() {
        return "no keys".to_owned();
    }
    let keys: Vec<String> = keys.iter().map(|keys| as_written(keys)).collect();
    keys.join(" or ")
}

pub(super) fn describe_one(command: &str, cx: &App) -> Reply {
    let (id, label) = match find(command) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    match read() {
        Ok((_, keymap)) => Reply::text(format!("{label} has {}.", now(id, &keymap, cx))),
        Err(error) => Reply::failed(format!("Cannot read the shortcuts: {error:#}")),
    }
}

/// Each command with its keys, a line each.
pub(super) fn describe_all(cx: &App) -> String {
    let keymap = read().map_or_else(|_| Keymap::default(), |(_, keymap)| keymap);
    all().fold(String::new(), |mut told, (id, label)| {
        let keys = now(id, &keymap, cx);
        let _ = write!(told, "\n- `{PREFIX}{id}` = {keys}: {label}.");
        told
    })
}

pub(super) fn help(cx: &App) -> Reply {
    let guide = include_str!("help.md");
    Reply::text(format!(
        "{guide}\nCommands, all in the command palette, and their keys now:\n{}",
        describe_all(cx)
    ))
}

/// Gives `command` the keys `value` says, none for an empty text and its
/// default ones for `None`. The window binds them once it reads the file.
pub(super) fn set(command: &str, value: Option<&Value>, cx: &App) -> Reply {
    let (id, label) = match find(command) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let Some(file) = vortex_settings::user_keybindings_path() else {
        return Reply::failed("There is no folder for the keyboard shortcuts.".to_owned());
    };
    let changed = read().and_then(|(user, keymap)| changed(&user, &keymap, (id, value), cx));
    let written = changed.and_then(|text| {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Ok(std::fs::write(&file, text)?)
    });
    match written.and_then(|()| read()) {
        Ok((_, keymap)) => Reply::text(format!("{label} has {} now.", now(id, &keymap, cx))),
        Err(error) => Reply::failed(format!("Not set: {error:#}")),
    }
}

/// The user's file with the command's new keys; refused where the page
/// would refuse them or ask.
fn changed(
    user: &str,
    keymap: &Keymap,
    (id, value): (&str, Option<&Value>),
    cx: &App,
) -> anyhow::Result<String> {
    let Some(value) = value else {
        return vortex_keymap::reset(user, id);
    };
    let Some(keys) = value.as_str() else {
        anyhow::bail!("the keys are a text such as \"ctrl+shift+n\"");
    };
    if keys.trim().is_empty() {
        return vortex_keymap::rebind(user, id, None);
    }
    let pressed = vortex_keymap::to_gpui_keystrokes(keys)
        .map_err(|error| anyhow::anyhow!("`{keys}`: {error}"))?;
    let chords = keys::chords(&pressed);
    anyhow::ensure!(chords.len() < 3, "at most two presses after each other");
    if chords.first().is_none_or(keys::types) {
        anyhow::bail!(alone(keys));
    }
    if let Some(clash) = keys::clashes(id, &pressed, keymap, cx).first() {
        anyhow::bail!(
            "{keys} is used by {} (`{PREFIX}{}`). Give that one other keys first, if the user agrees.",
            clash.label,
            clash.id
        );
    }
    vortex_keymap::rebind(user, id, Some(keys))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SPLIT: &str = "workbench.action.splitEditor";

    #[gpui_kit::test]
    fn an_agent_gives_keys_the_page_would_give(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::config::init);
        let keymap = vortex_keymap::resolve(None, Platform::current()).unwrap();
        cx.update(|cx| {
            let change = |value: &Value| changed("", &keymap, (SPLIT, Some(value)), cx);
            let written = change(&json!("ctrl+alt+7")).unwrap();
            assert!(written.contains("ctrl+alt+7"), "{written}");
            let typed = change(&json!("x")).unwrap_err().to_string();
            assert!(typed.starts_with("X alone"), "{typed}");
            let open = keys::keys_of("workbench.action.quickOpen", &keymap, cx);
            let used = change(&json!(as_written(&open[0]))).unwrap_err();
            assert!(used.to_string().contains("used by Go to File"), "{used}");
            assert!(change(&json!(7)).is_err());
            let told = describe_all(cx);
            assert!(told.contains("Add Cursor Below."), "{told}");
        });
    }
}
