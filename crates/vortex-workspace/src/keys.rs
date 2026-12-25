//! What every command's keys are: `keybindings.json` over the defaults, and
//! under both the keys the text boxes come with.

use std::rc::Rc;

use gpui_kit::{
    App, KeyBinding, KeyBindingContextPredicate, Keystroke, NoAction, OperatingSystem,
    component::kbd::Kbd,
};
use vortex_keymap::{Binding, Keymap, Platform};

use crate::commands::{self, COMMANDS, TEXT_COMMANDS, TextCommand};

/// Where the text commands' keys count without a `when`.
const TEXT_CONTEXT: &str = "Input";
/// The `when` of a binding for terminals alone.
const IN_TERMINALS: &str = "terminalFocus";

/// Binds every key again, after the user's file changed; what is wrong with
/// it in words.
pub fn reload(cx: &mut App) -> Vec<String> {
    let user =
        vortex_settings::user_keybindings_path().and_then(|p| std::fs::read_to_string(p).ok());
    let keymap = match vortex_keymap::resolve(user.as_deref(), Platform::current()) {
        Ok(keymap) => keymap,
        Err(error) => return vec![format!("{error:#}")],
    };
    let (bindings, diagnostics) = build_bindings(&keymap, cx);
    let mut all = crate::config::component_bindings(cx).to_vec();
    all.retain(|binding| !taken_out(binding, &keymap));
    all.extend(bindings);
    cx.clear_key_bindings();
    cx.bind_keys(all);
    crate::menus::set(cx);
    diagnostics
}

/// Whether the user took the keys of `binding` from its text command.
fn taken_out(binding: &KeyBinding, keymap: &Keymap) -> bool {
    let name = binding.action().name();
    let Some(command) = TEXT_COMMANDS.iter().find(|it| it.action == name) else {
        return false;
    };
    let mut removed = keymap.removed.iter().filter(|(id, _)| id == command.id);
    removed.any(|(_, keys)| keys.as_ref().is_none_or(|keys| *keys == written(binding)))
}

/// The keys of `binding` as the keymap writes them.
pub fn written(binding: &KeyBinding) -> String {
    let chords = binding.keystrokes().iter();
    let chords: Vec<String> = chords
        .map(|chord| chord_text(chord.inner(), "super", "-"))
        .collect();
    chords.join(" ")
}

/// `keystroke` as `keybindings.json` writes it, such as `cmd+shift+p`.
pub fn file_text(keystroke: &Keystroke) -> String {
    chord_text(keystroke, "meta", "+")
}

/// `platform` is what the Windows key is called.
fn chord_text(keystroke: &Keystroke, platform: &'static str, between: &str) -> String {
    let modifiers = keystroke.modifiers;
    let platform = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        platform
    };
    let held = [
        (modifiers.control, "ctrl"),
        (modifiers.alt, "alt"),
        (modifiers.shift, "shift"),
        (modifiers.platform, platform),
    ];
    let held = held
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name));
    held.chain([keystroke.key.as_str()])
        .collect::<Vec<_>>()
        .join(between)
}

/// The keys of the command `id`, as the keymap writes them.
pub fn keys_of(id: &str, keymap: &Keymap, cx: &App) -> Vec<String> {
    let text = TEXT_COMMANDS.iter().find(|command| command.id == id);
    let own = text.map_or_else(Vec::new, |command| own_keys(command, keymap, cx));
    let bound = keymap
        .bindings
        .iter()
        .filter(|binding| binding.command == id);
    own.into_iter()
        .chain(bound.map(|binding| binding.keystrokes.clone()))
        .collect()
}

/// The keys `command` came with that the user left it.
fn own_keys(command: &TextCommand, keymap: &Keymap, cx: &App) -> Vec<String> {
    crate::config::component_bindings(cx)
        .iter()
        .filter(|binding| binding.action().name() == command.action)
        .filter(|binding| !taken_out(binding, keymap))
        .map(written)
        .collect()
}

/// Another command that does something on the same keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub id: &'static str,
    pub label: &'static str,
    pub keys: String,
}

/// The other commands `keys`, as the keymap writes them, would take keys
/// from: those on the same keys, and those on keys that begin alike, as one
/// of the two would wait for the other.
pub fn clashes(id: &str, keys: &str, keymap: &Keymap, cx: &App) -> Vec<Clash> {
    let chords: Vec<&str> = keys.split(' ').collect();
    let meets = |other: &str| {
        let other: Vec<&str> = other.split(' ').collect();
        other.starts_with(&chords) || chords.starts_with(&other)
    };
    let all = COMMANDS.iter().map(|it| (it.id, it.label));
    let all = all.chain(TEXT_COMMANDS.iter().map(|it| (it.id, it.label)));
    all.filter(|(other, _)| *other != id)
        .flat_map(|(id, label)| {
            let keys = keys_of(id, keymap, cx).into_iter();
            keys.filter(|keys| meets(keys))
                .map(move |keys| Clash { id, label, keys })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether a text box would take `keystroke` as something typed or a move
/// in it, so no command can have it alone.
pub fn types(keystroke: &Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    let held = modifiers.control || modifiers.alt || modifiers.platform;
    let function = keystroke.key.strip_prefix('f');
    let function = function.is_some_and(|number| number.parse::<u8>().is_ok());
    !held && !function
}

/// The presses `keys` are made of, as the keymap writes them.
pub fn chords(keys: &str) -> Vec<Keystroke> {
    let os = if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else {
        OperatingSystem::Unknown
    };
    keys.split(' ')
        .filter_map(|chord| Keystroke::parse_with_os(chord, os).ok())
        .collect()
}

/// `keys`, as the keymap writes them, as a person reads them: "Ctrl+K, then
/// Ctrl+S".
pub fn worded(keys: &str) -> String {
    let chords: Vec<String> = chords(keys).iter().map(Kbd::format).collect();
    chords.join(", then ")
}

fn build_bindings(keymap: &Keymap, cx: &App) -> (Vec<KeyBinding>, Vec<String>) {
    let mut diagnostics = keymap.diagnostics.clone();
    let mut bindings = Vec::new();
    let mut unknown_commands = 0_usize;
    let mut in_terminals = Vec::new();
    for binding in &keymap.bindings {
        match build_binding(binding, cx) {
            Ok(Some(key_binding)) if binding.when.as_deref() == Some(IN_TERMINALS) => {
                in_terminals.push(key_binding);
            }
            Ok(Some(key_binding)) => {
                bindings.push(key_binding);
                bindings.extend(left_to_the_shell(binding, cx));
            }
            Ok(None) => unknown_commands += 1,
            Err(message) => diagnostics.push(message),
        }
    }
    if unknown_commands > 0 {
        diagnostics.push(format!(
            "{unknown_commands} keybinding(s) skipped: their commands do not exist in Vortex"
        ));
    }
    // Last, so they win over what is left to the shell.
    bindings.extend(in_terminals);
    (bindings, diagnostics)
}

/// `Ok(None)` means the command is unknown, which is expected for keybindings
/// imported from VSCode and reported only as a count.
fn build_binding(binding: &Binding, cx: &App) -> Result<Option<KeyBinding>, String> {
    let text = TEXT_COMMANDS.iter().find(|it| it.id == binding.command);
    let action = match (commands::find(&binding.command), text) {
        (Some(spec), _) => spec.action(),
        (None, Some(text)) => cx
            .build_action(text.action, None)
            .map_err(|error| format!("`{}`: {error}", binding.command))?,
        (None, None) => return Ok(None),
    };
    let when = binding.when.as_deref();
    let context = match when {
        Some(when) => Some(context_for_when(when)?),
        None => text.map(|_| TEXT_CONTEXT),
    };
    let context = context
        .map(KeyBindingContextPredicate::parse)
        .transpose()
        .map_err(|error| format!("`{}`: {error}", when.unwrap_or_default()))?
        .map(Rc::new);
    KeyBinding::load(&binding.keystrokes, action, context, false, None, cx)
        .map(Some)
        .map_err(|error| {
            format!(
                "`{}` for `{}`: {error}",
                binding.keystrokes, binding.command
            )
        })
}

/// Takes the keys of `binding` back in terminals when it begins with one that
/// shells and what runs in them live by, such as Ctrl+W. macOS has Cmd for
/// its own commands.
fn left_to_the_shell(binding: &Binding, cx: &App) -> Option<KeyBinding> {
    // Closes the terminal it opened; to a shell it is one more Enter.
    let toggles = binding.command == "workbench.action.terminal.toggleTerminal";
    if cfg!(target_os = "macos") || toggles || !is_shells(binding) {
        return None;
    }
    let terminals = KeyBindingContextPredicate::parse("Terminal").ok()?;
    let (nothing, terminals) = (Box::new(NoAction {}), Some(Rc::new(terminals)));
    KeyBinding::load(&binding.keystrokes, nothing, terminals, false, None, cx).ok()
}

fn is_shells(binding: &Binding) -> bool {
    let first = binding.keystrokes.split(' ').next().unwrap_or_default();
    let key = first.strip_prefix("ctrl-");
    let mut key = key.unwrap_or_default().chars();
    let letter = |key: char| key.is_ascii_lowercase() || r"\]".contains(key);
    key.next().is_some_and(letter) && key.next().is_none()
}

/// Supported VSCode `when` clauses and the GPUI key context each maps to.
fn context_for_when(when: &str) -> Result<&'static str, String> {
    match when.trim() {
        "editorTextFocus" | "editorFocus" | "textInputFocus" => Ok("Input && mode == editor"),
        "filesExplorerFocus" | "explorerViewletFocus" => Ok("FileTree"),
        IN_TERMINALS => Ok("Terminal"),
        "inQuickOpen" => Ok("Command"),
        // At a box's own depth, so a key it binds as well comes here first.
        "inChat" => Ok("Chat > Input || Chat"),
        other => Err(format!("unsupported `when` clause `{other}`")),
    }
}
