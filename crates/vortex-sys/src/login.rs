//! Starting a program with the environment a terminal has.

use std::{
    ffi::OsStr,
    path::Path,
    process::{Command, Stdio},
};

/// Starts the first of the shell's arguments with the rest.
const POSIX: &str = "exec \"$0\" \"$@\"";
const FISH: &str = "exec $argv";
/// macOS's own login shell, for one whose language is not known: the app
/// would else not open at all.
const FALLBACK: &str = "/bin/zsh";

/// The command that runs `program` through the user's login `shell`, in its
/// place.
#[must_use]
pub fn through_login_shell(shell: Option<&OsStr>, program: &Path) -> Command {
    let shell = shell.unwrap_or_default();
    let name = Path::new(shell).file_name().and_then(OsStr::to_str);
    let (shell, start) = match name {
        Some("fish") => (shell, FISH),
        Some("bash" | "dash" | "ksh" | "sh" | "zsh") => (shell, POSIX),
        _ => (OsStr::new(FALLBACK), POSIX),
    };
    let mut command = Command::new(shell);
    command
        .args(["-l", "-i", "-c", start])
        .arg(program)
        // An interactive shell must not wait on the keyboard.
        .stdin(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(shell: &str) -> Vec<String> {
        let command = through_login_shell(Some(OsStr::new(shell)), Path::new("/a b/vortex"));
        let words = std::iter::once(command.get_program()).chain(command.get_args());
        words
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn each_shell_is_told_in_its_own_language() {
        let fish = words("/opt/homebrew/bin/fish");
        assert_eq!(fish[0], "/opt/homebrew/bin/fish");
        assert_eq!(fish[4..], ["exec $argv", "/a b/vortex"]);
        assert_eq!(words("/bin/zsh")[4], POSIX);
        assert_eq!(words("/usr/local/bin/nu")[0], FALLBACK);
    }

    #[cfg(unix)]
    #[test]
    fn the_program_gets_its_arguments_as_they_are() {
        let mut command = through_login_shell(Some(OsStr::new("/bin/sh")), Path::new("printf"));
        let output = command.args(["<%s>", "a b", "$HOME"]).output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(said.ends_with("<a b><$HOME>"), "{said}");
    }
}
