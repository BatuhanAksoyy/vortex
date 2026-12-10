//! Pipes a program talks over beside its standard streams, as Chromium's
//! `DevTools` pipe is. Unix hands them over by descriptor number through a
//! shell instead; see the browser's launch.

use std::io::{PipeReader, PipeWriter};

/// Two pipes for a program to start with: it reads what Vortex writes to
/// [`Self::input`] and writes what Vortex reads from [`Self::output`]. Its
/// own ends are open in Vortex until [`Self::started`], and inherited by
/// whatever Vortex starts meanwhile, so the program is started right after.
pub struct ChildPipes {
    pub input: PipeWriter,
    pub output: PipeReader,
    reads: PipeReader,
    writes: PipeWriter,
}

impl ChildPipes {
    /// # Errors
    /// When the system has no pipe to give.
    pub fn new() -> std::io::Result<Self> {
        let (reads, input) = std::io::pipe()?;
        let (output, writes) = std::io::pipe()?;
        inherit(&reads)?;
        inherit(&writes)?;
        Ok(Self {
            input,
            output,
            reads,
            writes,
        })
    }

    /// The program's ends, as the numbers of their handles: the one it
    /// reads, then the one it writes.
    #[must_use]
    pub fn handles(&self) -> (usize, usize) {
        (raw(&self.reads), raw(&self.writes))
    }

    /// Closes the program's ends here once it has its own, so Vortex hears
    /// when it closes them; Vortex's ends are what remains.
    #[must_use]
    pub fn started(self) -> (PipeWriter, PipeReader) {
        (self.input, self.output)
    }
}

fn raw(handle: &impl std::os::windows::io::AsRawHandle) -> usize {
    handle.as_raw_handle().addr()
}

/// Lets programs Vortex starts have `handle`. The standard library makes
/// every handle uninheritable and offers no safe way back.
#[expect(
    unsafe_code,
    reason = "SetHandleInformation on a handle this process owns and keeps open"
)]
fn inherit(handle: &impl std::os::windows::io::AsRawHandle) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

    // SAFETY: the handle is valid: it is borrowed from a pipe end that
    // outlives the call. Only its inherit flag changes.
    let set = unsafe {
        SetHandleInformation(
            handle.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    };
    if set == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};

    use super::ChildPipes;

    #[test]
    fn a_child_reads_and_writes_the_pipes_it_is_told_of() {
        let pipes = ChildPipes::new().unwrap();
        let (reads, writes) = pipes.handles();
        // Opens the pipes by handle number, as Chromium does with
        // `--remote-debugging-io-pipes`, and answers one line with another.
        let script = format!(
            "$i = New-Object IO.StreamReader([IO.Pipes.AnonymousPipeClientStream]::new('In', '{reads}'));\
             $o = New-Object IO.StreamWriter([IO.Pipes.AnonymousPipeClientStream]::new('Out', '{writes}'));\
             $o.WriteLine('got ' + $i.ReadLine()); $o.Flush()"
        );
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .spawn()
            .unwrap();
        let (mut input, output) = pipes.started();
        writeln!(input, "hello").unwrap();
        let mut line = String::new();
        BufReader::new(output).read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), "got hello");
        assert!(child.wait().unwrap().success());
    }
}
