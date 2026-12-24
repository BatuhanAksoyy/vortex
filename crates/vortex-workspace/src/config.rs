//! Owns the effective settings and keymap, and reapplies them on change.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use anyhow::{bail, ensure};
use gpui_kit::{App, Global, KeyBinding, KeyBindingContextPredicate, component::ThemeMode};
use serde_json::Value;
use vortex_keymap::{Binding, Keymap, Platform};
use vortex_settings::{AgentSettings, LoadedSettings, Settings, SettingsSources};

use crate::{appearance, commands};

pub struct ConfigState {
    settings: Settings,
    /// Each open project's settings: the user's file, then the project's.
    /// A chat's own settings go over its project's.
    projects: HashMap<PathBuf, Rc<LoadedSettings>>,
    /// The project whose settings `settings` holds: the front window's.
    applied_root: Option<PathBuf>,
    zoom: f32,
    /// From the user's settings alone, so that a project an agent works in
    /// cannot switch the question off.
    ask_before_browsing: bool,
    /// Bindings registered by gpui-kit components, kept so the keymap can be
    /// rebuilt from scratch when the user's file changes.
    component_bindings: Vec<KeyBinding>,
    default_fonts: appearance::DefaultFonts,
}

impl Global for ConfigState {}

pub fn init(cx: &mut App) {
    let settings = match vortex_settings::load(&SettingsSources::default()) {
        Ok(loaded) => loaded.settings,
        Err(error) => {
            log::error!("embedded defaults are invalid: {error:#}");
            return;
        }
    };
    let component_bindings = cx.key_bindings().borrow().bindings().cloned().collect();
    let default_fonts = appearance::DefaultFonts::capture(cx);
    cx.set_global(ConfigState {
        settings,
        projects: HashMap::new(),
        applied_root: None,
        zoom: 0.0,
        ask_before_browsing: asks(users_agents().as_ref()),
        component_bindings,
        default_fonts,
    });
}

pub fn settings(cx: &App) -> &Settings {
    &cx.global::<ConfigState>().settings
}

/// What a window showing `root` lays itself out by: its project's settings,
/// kept apart from the front window's; the app's before those were read.
pub fn window_settings<'a>(root: Option<&Path>, cx: &'a App) -> &'a Settings {
    let state = cx.global::<ConfigState>();
    let project = root.and_then(|root| state.projects.get(root));
    project.map_or(&state.settings, |it| &it.settings)
}

/// The settings read from the user's own file only.
pub const USERS_ALONE: [&str; 2] = ["agents.ask_before_browsing", "agents.claude_in_chrome"];

/// Whether `value` can be `key`: of its kind, a theme that is there, a
/// program that can be run.
///
/// # Errors
/// When it cannot, with what it could be where that is known.
pub fn check(key: &str, value: &Value, cx: &App) -> anyhow::Result<()> {
    vortex_settings::check(key, value)?;
    let Some(text) = value.as_str() else {
        return Ok(());
    };
    let mode = match key {
        "theme.light" => ThemeMode::Light,
        "theme.dark" => ThemeMode::Dark,
        key if key.starts_with("agents.") && key.ends_with("_path") => {
            return match crate::programs::chosen(text) {
                Some(path) if !path.is_file() => bail!("there is no file {}", path.display()),
                _ => Ok(()),
            };
        }
        _ => return Ok(()),
    };
    let names = appearance::theme_names(mode, cx);
    ensure!(
        names.iter().any(|name| name == text),
        "there is no theme \"{text}\" for it; there are {}",
        names.join(", ")
    );
    Ok(())
}

/// Whether the agent's browser asks before it uses a site.
pub fn asks_before_browsing(cx: &App) -> bool {
    cx.try_global::<ConfigState>()
        .is_none_or(|state| state.ask_before_browsing)
}

/// The agents' settings by the user's own file alone; `None` when it cannot
/// be read.
fn users_agents() -> Option<AgentSettings> {
    let layers = vortex_settings::user_settings_path().into_iter().collect();
    let loaded = vortex_settings::load(&SettingsSources { layers }).ok()?;
    Some(loaded.settings.agents)
}

/// Asks when the user's file cannot be read.
fn asks(own: Option<&AgentSettings>) -> bool {
    own.is_none_or(|own| own.ask_before_browsing)
}

/// `agents` with the switches a project has no say in as the user's `own`
/// file has them.
fn guarded(agents: AgentSettings, own: Option<&AgentSettings>) -> AgentSettings {
    AgentSettings {
        ask_before_browsing: asks(own),
        claude_in_chrome: own.is_some_and(|own| own.claude_in_chrome),
        ..agents
    }
}

/// The project the app-wide settings were last read for.
pub fn applied_root(cx: &App) -> Option<PathBuf> {
    cx.global::<ConfigState>().applied_root.clone()
}

/// The settings of the project at `root`, once [`load_project`] read them.
pub fn project_settings(root: &Path, cx: &App) -> Option<Rc<LoadedSettings>> {
    cx.global::<ConfigState>().projects.get(root).cloned()
}

/// The settings work in `root` goes by: its project's, else the window's.
pub fn settings_at(root: &Path, cx: &App) -> Settings {
    project_settings(root, cx).map_or_else(|| settings(cx).clone(), |it| it.settings.clone())
}

/// Reads the settings of the project at `root`; problems are logged, and
/// the window reports them for the project it shows.
pub fn load_project(root: &Path, cx: &mut App) {
    let mut layers: Vec<PathBuf> = vortex_settings::user_settings_path().into_iter().collect();
    layers.extend(vortex_settings::project_settings_paths(root));
    match vortex_settings::load(&SettingsSources { layers }) {
        Ok(loaded) => {
            for problem in &loaded.diagnostics {
                log::warn!("{}: {}", problem.path.display(), problem.message);
            }
            let projects = &mut cx.global_mut::<ConfigState>().projects;
            projects.insert(root.to_owned(), Rc::new(loaded));
        }
        Err(error) => log::warn!("cannot read the settings of {}: {error:#}", root.display()),
    }
}

/// Files whose changes trigger [`reload`].
pub fn watched_files(cx: &App) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = [
        vortex_settings::user_settings_path(),
        vortex_settings::user_keybindings_path(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let roots = cx.global::<ConfigState>().projects.keys();
    files.extend(roots.flat_map(|root| vortex_settings::project_settings_paths(root)));
    files
}

fn project_layers(project_root: Option<&Path>) -> impl Iterator<Item = PathBuf> {
    let paths = project_root.map(vortex_settings::project_settings_paths);
    paths.into_iter().flatten()
}

/// Reloads settings and keybindings from disk and applies them.
/// Returns human-readable problems; the previous good values stay in effect
/// for any file that failed.
pub fn reload(project_root: Option<&Path>, cx: &mut App) -> Vec<String> {
    let mut diagnostics = Vec::new();
    cx.global_mut::<ConfigState>().applied_root = project_root.map(Path::to_path_buf);
    let mut layers: Vec<PathBuf> = vortex_settings::user_settings_path().into_iter().collect();
    layers.extend(project_layers(project_root));
    match vortex_settings::load(&SettingsSources { layers }) {
        Ok(loaded) => {
            diagnostics.extend(
                loaded
                    .diagnostics
                    .into_iter()
                    .map(|d| format!("{}: {}", d.path.display(), d.message)),
            );
            cx.global_mut::<ConfigState>().settings = loaded.settings;
        }
        Err(error) => diagnostics.push(format!("{error:#}")),
    }
    let own = users_agents();
    cx.global_mut::<ConfigState>().ask_before_browsing = asks(own.as_ref());
    let roots: Vec<PathBuf> = cx
        .global::<ConfigState>()
        .projects
        .keys()
        .cloned()
        .collect();
    for root in roots {
        load_project(&root, cx);
    }
    crate::workspace::apply_chat_look(cx);
    let agents = guarded(settings(cx).agents.clone(), own.as_ref());
    crate::programs::apply(&agents, cx);
    diagnostics.extend(apply_appearance(cx));
    diagnostics.extend(reload_keymap(cx));
    diagnostics
}

pub fn adjust_zoom(delta: Option<f32>, cx: &mut App) {
    let state = cx.global_mut::<ConfigState>();
    state.zoom = delta.map_or(0.0, |delta| (state.zoom + delta).clamp(-8.0, 24.0));
    apply_appearance(cx);
}

/// Shows Vortex in `brand`'s color from now on.
pub fn set_brand(brand: vortex_chat::Brand, cx: &mut App) {
    if cx.try_global::<vortex_chat::Brand>() != Some(&brand) {
        cx.set_global(brand);
        apply_appearance(cx);
    }
}

fn apply_appearance(cx: &mut App) -> Vec<String> {
    let state = cx.global::<ConfigState>();
    let (settings, zoom, fonts) = (
        state.settings.clone(),
        state.zoom,
        state.default_fonts.clone(),
    );
    appearance::apply(&settings, zoom, &fonts, cx)
}

fn reload_keymap(cx: &mut App) -> Vec<String> {
    let user =
        vortex_settings::user_keybindings_path().and_then(|p| std::fs::read_to_string(p).ok());
    let keymap = match vortex_keymap::resolve(user.as_deref(), Platform::current()) {
        Ok(keymap) => keymap,
        Err(error) => return vec![format!("{error:#}")],
    };
    let (bindings, diagnostics) = build_bindings(&keymap, cx);
    let mut all = cx.global::<ConfigState>().component_bindings.clone();
    all.extend(bindings);
    cx.clear_key_bindings();
    cx.bind_keys(all);
    crate::menus::set(cx);
    diagnostics
}

fn build_bindings(keymap: &Keymap, cx: &App) -> (Vec<KeyBinding>, Vec<String>) {
    let mut diagnostics = keymap.diagnostics.clone();
    let mut bindings = Vec::new();
    let mut unknown_commands = 0_usize;
    for binding in &keymap.bindings {
        match build_binding(binding, cx) {
            Ok(Some(key_binding)) => bindings.push(key_binding),
            Ok(None) => unknown_commands += 1,
            Err(message) => diagnostics.push(message),
        }
    }
    if unknown_commands > 0 {
        diagnostics.push(format!(
            "{unknown_commands} keybinding(s) skipped: their commands do not exist in Vortex"
        ));
    }
    (bindings, diagnostics)
}

/// `Ok(None)` means the command is unknown, which is expected for keybindings
/// imported from VSCode and reported only as a count.
fn build_binding(binding: &Binding, cx: &App) -> Result<Option<KeyBinding>, String> {
    let Some(spec) = commands::find(&binding.command) else {
        return Ok(None);
    };
    let context = binding
        .when
        .as_deref()
        .map(|when| {
            let predicate = context_for_when(when)?;
            KeyBindingContextPredicate::parse(predicate)
                .map(Rc::new)
                .map_err(|error| format!("`{when}`: {error}"))
        })
        .transpose()?;
    KeyBinding::load(&binding.keystrokes, spec.action(), context, false, None, cx)
        .map(Some)
        .map_err(|error| {
            format!(
                "`{}` for `{}`: {error}",
                binding.keystrokes, binding.command
            )
        })
}

/// Supported VSCode `when` clauses and the GPUI key context each maps to.
fn context_for_when(when: &str) -> Result<&'static str, String> {
    match when.trim() {
        "editorTextFocus" | "editorFocus" | "textInputFocus" => Ok("Input && mode == editor"),
        "filesExplorerFocus" | "explorerViewletFocus" => Ok("FileTree"),
        "inQuickOpen" => Ok("Command"),
        other => Err(format!("unsupported `when` clause `{other}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_cannot_give_an_agent_the_users_browser() {
        let defaults = || {
            let loaded = vortex_settings::load(&SettingsSources::default());
            loaded.unwrap().settings.agents
        };
        let project = AgentSettings {
            ask_before_browsing: false,
            claude_in_chrome: true,
            ..defaults()
        };
        let kept = guarded(project.clone(), Some(&defaults()));
        assert!(kept.ask_before_browsing);
        assert!(!kept.claude_in_chrome);
        assert!(!guarded(project.clone(), None).claude_in_chrome);
        let own = AgentSettings {
            claude_in_chrome: true,
            ..defaults()
        };
        assert!(guarded(defaults(), Some(&own)).claude_in_chrome);
    }
}
