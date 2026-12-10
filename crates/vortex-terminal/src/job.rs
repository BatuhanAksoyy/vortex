//! Whether the shell runs a program in front, which closing the terminal
//! would end.

/// A shell that cannot be asked counts as idle: the user is not to be held
/// back by a failed lookup.
#[cfg(unix)]
pub(crate) fn is_busy(shell: u32, wrapped: bool) -> bool {
    let asked = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,pgid=,tpgid="])
        .stdin(std::process::Stdio::null())
        .output();
    asked.is_ok_and(|output| {
        let rows = String::from_utf8_lossy(&output.stdout);
        runs_a_job(&rows, shell, wrapped)
    })
}

/// A Windows console has no foreground process group, so a shell runs a
/// program while it has a child: the shells on Windows start none of their
/// own at the prompt.
#[cfg(windows)]
pub(crate) fn is_busy(shell: u32, _wrapped: bool) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    let Ok(mut system) = System::new() else {
        return false;
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let shell = Pid::from_u32(shell);
    system
        .processes()
        .values()
        .any(|process| process.parent() == Some(shell))
}

/// Whether another process group than the shell's has the terminal, from
/// `ps` rows of `pid ppid pgid tpgid`. The shell is the process `spawned`,
/// or its only child when `wrapped`; it leads its own group, so the
/// terminal's foreground group is that group while it waits at its prompt.
#[cfg(unix)]
pub(crate) fn runs_a_job(ps: &str, spawned: u32, wrapped: bool) -> bool {
    let mut rows = ps.lines().filter_map(|line| {
        let mut numbers = line.split_whitespace().map(str::parse::<u32>);
        match (
            numbers.next(),
            numbers.next(),
            numbers.next(),
            numbers.next(),
        ) {
            (Some(Ok(pid)), Some(Ok(parent)), Some(Ok(group)), Some(Ok(front))) => {
                Some((pid, parent, group, front))
            }
            _ => None,
        }
    });
    let is_shell = |&(pid, parent, ..): &(u32, u32, u32, u32)| {
        if wrapped {
            parent == spawned
        } else {
            pid == spawned
        }
    };
    rows.find(is_shell)
        .is_some_and(|(_, _, group, front)| front != 0 && front != group)
}

/// The process the pty started.
#[cfg(unix)]
pub(crate) fn shell_pid(pty: &alacritty_terminal::tty::Pty) -> u32 {
    pty.child().id()
}

/// The process the pty started; 0, which is no process, if it is gone.
#[cfg(windows)]
pub(crate) fn shell_pid(pty: &alacritty_terminal::tty::Pty) -> u32 {
    pty.child_watcher()
        .pid()
        .map_or(0, std::num::NonZeroU32::get)
}

/// The shell a new terminal starts: the user's login shell, which the pty
/// finds itself.
#[cfg(unix)]
pub(crate) fn default_shell() -> Option<alacritty_terminal::tty::Shell> {
    None
}

/// PowerShell 7 when it is installed, as Windows Terminal prefers it;
/// otherwise the pty's own default, the Windows PowerShell every Windows
/// has.
#[cfg(windows)]
pub(crate) fn default_shell() -> Option<alacritty_terminal::tty::Shell> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("pwsh.exe"))
        .find(|pwsh| pwsh.is_file())
        .map(|pwsh| {
            alacritty_terminal::tty::Shell::new(
                pwsh.to_string_lossy().into_owned(),
                vec!["-NoLogo".to_owned()],
            )
        })
}
