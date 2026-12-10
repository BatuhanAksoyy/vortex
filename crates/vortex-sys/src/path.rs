//! Paths as the user and other programs write them.

use std::path::{Path, PathBuf};

/// `path` with its links resolved, absolute. On Windows it keeps the drive
/// form (`C:\…`) rather than the `\\?\C:\…` one `std::fs::canonicalize`
/// gives, which git, the agents' CLIs and the user do not write and which
/// compares unequal to the same path written the usual way.
///
/// # Errors
/// When the path does not exist or cannot be read.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// A path another program wrote, such as git's `C:/repo` or `src/main.rs`, with
/// this system's separators, so it joins, shows and compares like the paths
/// Vortex reads from the file system.
#[must_use]
pub fn native(written: &str) -> PathBuf {
    Path::new(written).components().collect()
}

/// A path inside a project as git writes it and Vortex shows it on every
/// system: its parts with `/` between them, `docs/guide.md` also on Windows.
#[must_use]
pub fn slashed(path: &Path) -> String {
    let parts: Vec<_> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// `program` as `PATH` finds it, or the path itself when it names a folder.
/// On Windows a bare name is also tried with each extension `PATHEXT` lists,
/// in its order, so `claude` finds `claude.exe` and `codex` an npm
/// `codex.cmd`.
#[must_use]
pub fn find_program(program: &Path) -> Option<PathBuf> {
    if program.components().count() > 1 {
        return with_extensions(program)
            .into_iter()
            .find(|path| path.is_file());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| with_extensions(&dir.join(program)))
        .find(|candidate| candidate.is_file())
}

/// `path` as is, then, where the system runs programs by extension and it
/// has none, with each extension that makes it a program.
fn with_extensions(path: &Path) -> Vec<PathBuf> {
    let mut paths = vec![path.to_path_buf()];
    if cfg!(windows) && path.extension().is_none() {
        let listed = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
        paths.extend(
            listed
                .split(';')
                .filter(|extension| !extension.is_empty())
                .map(|extension| {
                    let mut name = path.as_os_str().to_owned();
                    name.push(extension.to_ascii_lowercase());
                    PathBuf::from(name)
                }),
        );
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_on_path_and_its_path_kept_plain() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "tool.cmd" } else { "tool" };
        std::fs::write(dir.path().join(name), "").unwrap();
        let found = find_program(&dir.path().join("tool")).unwrap();
        assert_eq!(found, dir.path().join(name));
        let plain = canonical(&found).unwrap();
        assert!(!plain.to_string_lossy().starts_with(r"\\?\"), "{plain:?}");
        assert_eq!(find_program(&dir.path().join("none")), None);
    }

    #[test]
    fn a_written_path_takes_the_system_s_separators() {
        let written = native("src/main.rs");
        assert_eq!(written, Path::new("src").join("main.rs"));
        assert_eq!(native(""), PathBuf::new());
        assert_eq!(slashed(&written), "src/main.rs");
    }
}
