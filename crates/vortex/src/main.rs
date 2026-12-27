// Started from the Start menu or Explorer, Vortex is a window, not a console
// program with a console window beside it. Debug builds keep the console for
// their log. `vortex mcp` still has the pipes its agent starts it with.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use gpui_kit::AppContext as _;
use vortex_accounts::Accounts;
use vortex_bridge::{Claim, Instance, Start};

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|first| first == "mcp")
    {
        // An agent's tool server; its standard streams are the protocol's.
        if let Err(error) = vortex_bridge::relay() {
            log::error!("{error:#}");
            std::process::exit(1);
        }
        return;
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    take_login_environment();
    vortex_update::tidy();
    let folder = project_folder();
    let instance = match claim(folder.clone()) {
        Some(Claim::Told) => return,
        Some(Claim::First(instance, starts)) => Some((instance, starts)),
        None => None,
    };

    gpui_kit::application()
        .with_assets(vortex_workspace::Assets)
        .run(move |cx| {
            // Notifications come under this name; the Windows setup gives its
            // shortcuts the same identifier.
            cx.set_app_identity("io.github.batuhanaksoyy.vortex", "Vortex");
            gpui_kit::init(cx);
            vortex_workspace::init(cx);
            vortex_workspace::watch_updates(cx);
            if let Some((instance, starts)) = instance {
                vortex_workspace::hear_starts(instance, starts, cx);
            }

            let accounts = cx.new(|_| load_accounts());
            vortex_workspace::open_first_window(folder, accounts, vortex_accounts::data_dir(), cx);
        });
}

/// Started from Finder or the Dock, an app gets the system's bare `PATH`,
/// and Vortex would find none of the CLIs, git or Node the user installed.
/// From an app bundle Vortex starts itself again through the user's login
/// shell, in the same process, to run with the environment a terminal has.
#[cfg(target_os = "macos")]
fn take_login_environment() {
    use std::os::unix::process::CommandExt as _;
    /// Set once Vortex runs through the user's login shell, so it does so once.
    const THROUGH_SHELL: &str = "VORTEX_LOGIN_SHELL";

    if std::env::var_os(THROUGH_SHELL).is_some() || vortex_update::running_bundle().is_none() {
        return;
    }
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    // macOS's own login shell, should the app be given none.
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let error = std::process::Command::new(shell)
        .args(["-l", "-i", "-c", "exec \"$0\" \"$@\""])
        .arg(program)
        .args(std::env::args_os().skip(1))
        .env(THROUGH_SHELL, "1")
        // An interactive shell must not wait on the keyboard.
        .stdin(std::process::Stdio::null())
        .exec();
    log::warn!("Vortex runs without the login shell's environment: {error}");
}

#[cfg(not(target_os = "macos"))]
fn take_login_environment() {}

/// The accounts added in Vortex. An unreadable list leaves only the default
/// account; adding one then starts a new list.
fn load_accounts() -> Accounts {
    let dir = vortex_accounts::data_dir().unwrap_or_else(|| std::env::temp_dir().join("vortex"));
    Accounts::load(dir.clone()).unwrap_or_else(|error| {
        log::error!("{error:#}");
        Accounts::empty(dir)
    })
}

/// Whether this is the Vortex to run, or another one was told to show itself.
/// Without an answer Vortex opens as if alone: a second window is better than
/// none.
fn claim(folder: Option<PathBuf>) -> Option<Claim> {
    let dir = vortex_accounts::data_dir()?;
    Instance::claim(&dir, &Start { folder })
        .inspect_err(|error| log::warn!("cannot look for a running Vortex: {error:#}"))
        .ok()
}

/// The folder given as the first argument; without one, Vortex opens what it
/// had open or asks for a folder.
fn project_folder() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::args_os().nth(1)?);
    let found = vortex_sys::canonical(&path).or_else(|_| std::path::absolute(&path));
    Some(found.unwrap_or(path))
}
