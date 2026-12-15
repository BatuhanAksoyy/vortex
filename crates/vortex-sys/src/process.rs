//! Starting programs and asking after them.

/// Vortex runs without a console on Windows, so each console program it
/// starts (git, the agents' CLIs, curl…) would open a console window of its
/// own unless told not to.
pub trait NoConsole {
    /// Starts the program without a window of its own; nothing elsewhere.
    fn no_console(&mut self) -> &mut Self;
}

/// `CREATE_NO_WINDOW` from the Windows API.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl NoConsole for std::process::Command {
    #[cfg(windows)]
    fn no_console(&mut self) -> &mut Self {
        std::os::windows::process::CommandExt::creation_flags(self, CREATE_NO_WINDOW)
    }

    #[cfg(not(windows))]
    fn no_console(&mut self) -> &mut Self {
        self
    }
}

impl NoConsole for async_process::Command {
    #[cfg(windows)]
    fn no_console(&mut self) -> &mut Self {
        async_process::windows::CommandExt::creation_flags(self, CREATE_NO_WINDOW)
    }

    #[cfg(not(windows))]
    fn no_console(&mut self) -> &mut Self {
        self
    }
}

/// Whether process `pid` still runs. `kill -0` asks without signalling it.
#[cfg(unix)]
#[must_use]
pub fn alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Whether process `pid` still runs.
#[cfg(windows)]
#[must_use]
pub fn alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    let Ok(mut system) = System::new() else {
        return false;
    };
    let pid = Pid::from_u32(pid);
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing(),
    );
    system.process(pid).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_alive_and_the_largest_pid_is_not() {
        assert!(alive(std::process::id()));
        assert!(!alive(i32::MAX.unsigned_abs()));
    }
}
