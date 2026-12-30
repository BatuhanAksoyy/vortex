//! Starting programs, asking after them and ending them.

#[cfg(unix)]
use std::{sync::mpsc, time::Duration};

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
    signal("-0", pid)
}

/// Sends process `pid` a signal; whether there was one to send it to.
#[cfg(unix)]
fn signal(signal: &str, pid: u32) -> bool {
    std::process::Command::new("kill")
        .args([signal, &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// How long a program that was asked to end may take over it.
#[cfg(unix)]
const PATIENCE: Duration = Duration::from_secs(2);

/// Ends `child` and waits until it is gone. It is asked first, so it can end
/// what it started: killed outright, it would leave that running with no one
/// to end it. One that does not listen is killed after all.
#[cfg(unix)]
pub async fn end(child: &mut async_process::Child) {
    let pid = child.id();
    if !signal("-TERM", pid) {
        let _ = child.kill();
    }
    let (ended, waits) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        if waits.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
            signal("-KILL", pid);
        }
    });
    let _ = child.status().await;
    drop(ended);
}

/// Ends `child` and waits until it is gone. Windows has no way to ask a
/// program without a window.
#[cfg(windows)]
pub async fn end(child: &mut async_process::Child) {
    let _ = child.kill();
    let _ = child.status().await;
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

    /// Runs `script` until it says a word and ends it; how long that took.
    #[cfg(unix)]
    fn ended(script: &str) -> Duration {
        use std::io::{BufRead as _, BufReader};
        let (reader, writer) = std::io::pipe().unwrap();
        let mut child = async_process::Command::new("sh")
            .args(["-c", script])
            .stdout(writer)
            .spawn()
            .unwrap();
        let mut said = String::new();
        BufReader::new(reader).read_line(&mut said).unwrap();
        let begun = std::time::Instant::now();
        wait_for(end(&mut child));
        begun.elapsed()
    }

    #[cfg(unix)]
    fn wait_for(future: impl Future<Output = ()>) {
        struct Wake(std::thread::Thread);
        impl std::task::Wake for Wake {
            fn wake(self: std::sync::Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = std::sync::Arc::new(Wake(std::thread::current())).into();
        let mut context = std::task::Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        while future.as_mut().poll(&mut context).is_pending() {
            std::thread::park();
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_is_asked_before_it_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let tidied = dir.path().join("tidied");
        let took = ended(&format!(
            "trap 'touch {}; exit' TERM; echo ready; while :; do sleep 0.05; done",
            tidied.display()
        ));
        assert!(tidied.exists());
        assert!(took < PATIENCE);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_does_not_listen_is_killed() {
        let took = ended("trap '' TERM; echo ready; while :; do sleep 0.1; done");
        assert!(took >= PATIENCE, "{took:?}");
    }
}
