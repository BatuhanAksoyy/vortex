//! What the command line asks for.

use std::{ffi::OsString, path::Path};

use vortex_bridge::Start;

const HELP: &str = "\
Usage: vortex [folder or file]

Opens a folder as a project, or a file in the project it is in. Without one,
Vortex opens what it had open.

Options:
  -h, --help     Show this
  -V, --version  Show the version";

#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Open(Start),
    /// To be written out, and nothing more.
    Say(String),
    /// Why there is nothing to do.
    Refuse(String),
}

/// What `first`, the first argument, asks for.
pub fn read(first: Option<OsString>) -> Asked {
    let Some(first) = first else {
        return Asked::Open(Start::default());
    };
    match first.to_str() {
        Some("-h" | "--help") => return Asked::Say(HELP.to_owned()),
        Some("-V" | "--version") => {
            return Asked::Say(format!("vortex {}", env!("CARGO_PKG_VERSION")));
        }
        // What older macOS starts an app with.
        Some(option) if option.starts_with("-psn_") => return Asked::Open(Start::default()),
        Some(option) if option.starts_with('-') => {
            return Asked::Refuse(format!("There is no option {option}. See vortex --help."));
        }
        _ => {}
    }
    open(Path::new(&first))
}

fn open(path: &Path) -> Asked {
    let Ok(found) = vortex_sys::canonical(path) else {
        return Asked::Refuse(format!("{} is not there.", path.display()));
    };
    if found.is_dir() {
        return Asked::Open(Start {
            folder: Some(found),
            file: None,
        });
    }
    let beside = found.parent().map(Path::to_owned);
    let repository = beside
        .as_deref()
        .and_then(|it| vortex_git::top_folder(it).ok());
    Asked::Open(Start {
        folder: repository.or(beside),
        file: Some(found),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(path: &Path) -> Start {
        match read(Some(path.into())) {
            Asked::Open(start) => start,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_file_opens_with_the_folder_it_is_in() {
        let dir = tempfile::tempdir().unwrap();
        let root = vortex_sys::canonical(dir.path()).unwrap();
        let file = root.join("a.txt");
        std::fs::write(&file, "").unwrap();
        let start = opened(&file);
        assert_eq!(start.folder.as_ref(), Some(&root));
        assert_eq!(start.file, Some(file));
        assert_eq!(opened(&root).folder, Some(root));
        assert_eq!(opened(dir.path()).file, None);
    }

    #[test]
    fn options_and_what_is_not_there_open_nothing() {
        let said = read(Some("--version".into()));
        let version = format!("vortex {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(said, Asked::Say(version));
        assert!(matches!(read(Some("--help".into())), Asked::Say(_)));
        assert!(matches!(read(Some("--nope".into())), Asked::Refuse(_)));
        let missing = read(Some("/nowhere/at/all".into()));
        assert_eq!(
            missing,
            Asked::Refuse("/nowhere/at/all is not there.".into())
        );
        assert_eq!(read(None), Asked::Open(Start::default()));
    }
}
