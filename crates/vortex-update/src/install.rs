//! Putting a downloaded app in place of the running one. Every system lets
//! the running app be moved aside and another put where it was: macOS its
//! bundle, Windows and Linux its program. The new one takes over once it
//! starts.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context as _, bail};
use vortex_sys::NoConsole as _;

/// What the archive holds and what takes the running app's place; the
/// release workflow packs it so.
#[cfg(target_os = "macos")]
const APP: &str = "Vortex.app";
#[cfg(windows)]
const APP: &str = "vortex.exe";
#[cfg(all(unix, not(target_os = "macos")))]
const APP: &str = "vortex";

/// Where an update unpacks, beside the app so moving it in is a rename on
/// the same disk; the number is the process's.
const WORK: &str = ".vortex-update-";

/// The installed app the running Vortex is, if it runs from one rather
/// than from a build folder: the app bundle on macOS, the program itself
/// elsewhere.
#[must_use]
pub fn running_bundle() -> Option<PathBuf> {
    let program = vortex_sys::canonical(&std::env::current_exe().ok()?).ok()?;
    installed(&program)
}

#[cfg(target_os = "macos")]
fn installed(program: &Path) -> Option<PathBuf> {
    let mut folders = program.ancestors();
    let bundle = folders.find(|folder| folder.extension().is_some_and(|it| it == "app"))?;
    Some(bundle.to_owned())
}

/// Cargo marks its build folder with `CACHEDIR.TAG`; a program under one
/// is a build, which an update must not replace.
#[cfg(not(target_os = "macos"))]
fn installed(program: &Path) -> Option<PathBuf> {
    let built = program
        .ancestors()
        .any(|folder| folder.join("CACHEDIR.TAG").is_file());
    (!built).then(|| program.to_owned())
}

/// Downloads the archive at `url` and puts the app in it in place of
/// `bundle`. Until the new app is in place the old one is kept, and it
/// comes back if moving the new one in fails.
pub fn install(url: &str, bundle: &Path) -> anyhow::Result<()> {
    let Some(folder) = bundle.parent() else {
        bail!("{} is not in a folder", bundle.display());
    };
    let work = folder.join(format!("{WORK}{}", std::process::id()));
    let installed = unpack_and_swap(url, bundle, &work);
    // Windows keeps the old program, which still runs, until it ends;
    // `tidy` takes it away at the next start.
    let _ = std::fs::remove_dir_all(&work);
    installed
}

/// Takes away what earlier updates could not, beside the running app.
pub fn tidy() {
    let Some(folder) = running_bundle().and_then(|bundle| bundle.parent().map(Path::to_owned))
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let own = format!("{WORK}{}", std::process::id());
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(WORK) && name != own {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn unpack_and_swap(url: &str, bundle: &Path, work: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(work).with_context(|| format!("cannot create {}", work.display()))?;
    let archive = work.join("update");
    run(
        Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .arg("--output")
            .arg(&archive)
            .arg(url),
        "download the update",
    )?;
    let unpacked = work.join("unpacked");
    std::fs::create_dir_all(&unpacked)
        .with_context(|| format!("cannot create {}", unpacked.display()))?;
    run(&mut unpack(&archive, &unpacked), "unpack the update")?;
    let new = unpacked.join(APP);
    if !holds_app(&new) {
        bail!("the update holds no {APP}");
    }
    let old = work.join("old");
    std::fs::rename(bundle, &old)
        .with_context(|| format!("cannot move {} aside", bundle.display()))?;
    if let Err(error) = std::fs::rename(&new, bundle) {
        let _ = std::fs::rename(&old, bundle);
        return Err(error)
            .with_context(|| format!("cannot put the update at {}", bundle.display()));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn unpack(archive: &Path, into: &Path) -> Command {
    let mut command = Command::new("ditto");
    command.args(["-x", "-k"]).arg(archive).arg(into);
    command
}

/// Windows' own `tar` (bsdtar) reads zip archives as well.
#[cfg(not(target_os = "macos"))]
fn unpack(archive: &Path, into: &Path) -> Command {
    let mut command = Command::new("tar");
    command.arg("-xf").arg(archive).arg("-C").arg(into);
    command
}

#[cfg(target_os = "macos")]
fn holds_app(new: &Path) -> bool {
    new.join("Contents").is_dir()
}

#[cfg(not(target_os = "macos"))]
fn holds_app(new: &Path) -> bool {
    new.is_file()
}

fn run(command: &mut Command, doing: &str) -> anyhow::Result<()> {
    let output = command
        .no_console()
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot {doing}"))?;
    if !output.status.success() {
        bail!(
            "cannot {doing}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Starts the app at `bundle` as a new process; the running one is to quit
/// after.
pub fn relaunch(bundle: &Path) -> anyhow::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        let mut open = Command::new("open");
        open.arg("-n").arg(bundle);
        open
    } else {
        Command::new(bundle)
    };
    command
        .stdin(Stdio::null())
        .spawn()
        .context("cannot start the updated Vortex")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{path::Path, process::Command};

    use super::{APP, install};

    /// An installed app whose program says `program`.
    #[cfg(target_os = "macos")]
    fn app(at: &Path, program: &str) {
        let folder = at.join("Contents/MacOS");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("vortex"), program).unwrap();
    }

    #[cfg(not(target_os = "macos"))]
    fn app(at: &Path, program: &str) {
        std::fs::write(at, program).unwrap();
    }

    #[cfg(target_os = "macos")]
    fn program_of(app: &Path) -> String {
        std::fs::read_to_string(app.join("Contents/MacOS/vortex")).unwrap()
    }

    #[cfg(not(target_os = "macos"))]
    fn program_of(app: &Path) -> String {
        std::fs::read_to_string(app).unwrap()
    }

    /// Packs `folder`'s app as the release workflow does.
    fn pack(folder: &Path, archive: &Path) {
        let mut command = if cfg!(target_os = "macos") {
            let mut ditto = Command::new("ditto");
            ditto
                .args(["-c", "-k", "--keepParent"])
                .arg(folder.join(APP))
                .arg(archive);
            ditto
        } else {
            let mut tar = Command::new("tar");
            // `-a` picks zip or gzip by the archive's name.
            tar.arg("-a")
                .arg("-cf")
                .arg(archive)
                .arg("-C")
                .arg(folder)
                .arg(APP);
            tar
        };
        assert!(command.status().unwrap().success());
    }

    /// `file://` and the path as curl reads it: with forward slashes after
    /// a third slash on Windows.
    fn url(path: &Path) -> String {
        let path = path.to_string_lossy().replace('\\', "/");
        if path.starts_with('/') {
            format!("file://{path}")
        } else {
            format!("file:///{path}")
        }
    }

    #[test]
    fn the_downloaded_app_takes_the_running_ones_place() {
        let dir = tempfile::tempdir().unwrap();
        let built = dir.path().join("built");
        std::fs::create_dir_all(&built).unwrap();
        app(&built.join(APP), "new");
        let name = if cfg!(any(target_os = "macos", windows)) {
            "Vortex.zip"
        } else {
            "Vortex.tar.gz"
        };
        let archive = dir.path().join(name);
        pack(&built, &archive);
        let applications = dir.path().join("Applications");
        std::fs::create_dir_all(&applications).unwrap();
        let bundle = applications.join(APP);
        app(&bundle, "old");

        install(&url(&archive), &bundle).unwrap();
        assert_eq!(program_of(&bundle), "new");
        let left: Vec<_> = std::fs::read_dir(&applications).unwrap().collect();
        assert_eq!(left.len(), 1, "nothing is left beside it");

        let missing = url(&dir.path().join("none.zip"));
        assert!(install(&missing, &bundle).is_err());
        assert_eq!(
            program_of(&bundle),
            "new",
            "a failed update leaves the app as it was"
        );
    }
}
