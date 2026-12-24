//! A folder's first repository, and keeping out of commits what does not
//! belong in one.

use std::path::Path;

use crate::git;

/// What tools write into a project's folder or keep there for themselves,
/// and files of secrets.
const LEFT_OUT: [&str; 17] = [
    "node_modules/",
    "target/",
    ".venv/",
    "venv/",
    "__pycache__/",
    ".next/",
    ".nuxt/",
    ".gradle/",
    ".terraform/",
    ".dart_tool/",
    ".idea/",
    ".DS_Store",
    "Thumbs.db",
    ".env",
    ".env.local",
    ".env.development",
    ".env.production",
];

/// Makes `folder` a repository of its own, with nothing committed yet, on
/// the branch the user's configuration names, else on `main`.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn init(folder: &Path) -> anyhow::Result<()> {
    let named = git(folder, &["config", "--get", "init.defaultBranch"], &[0, 1])?;
    let args: &[&str] = if named.stdout.is_empty() {
        &["-c", "init.defaultBranch=main", "init", "--quiet"]
    } else {
        &["init", "--quiet"]
    };
    git(folder, args, &[0]).map(drop)
}

/// What in `folder` is best left out of its commits; empty when it has a
/// `.gitignore` already.
#[must_use]
pub fn best_ignored(folder: &Path) -> Vec<&'static str> {
    if folder.join(".gitignore").exists() {
        return Vec::new();
    }
    let there = |name: &&str| match name.strip_suffix('/') {
        Some(name) => folder.join(name).is_dir(),
        None => folder.join(name).is_file(),
    };
    LEFT_OUT.into_iter().filter(there).collect()
}

/// Adds `names` to the `.gitignore` at the top of `root`.
///
/// # Errors
/// When the file cannot be read or written.
pub fn ignore(root: &Path, names: &[String]) -> std::io::Result<()> {
    let path = root.join(".gitignore");
    let mut text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for name in names {
        text.push_str(name);
        text.push('\n');
    }
    std::fs::write(path, text)
}

/// Whether the file at `path` is by its name one that holds secrets.
#[must_use]
pub fn holds_secrets(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    let example = ["example", "sample", "template", "dist", "defaults"];
    let environment = name
        .strip_prefix(".env")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    let keys = [
        "id_rsa",
        "id_dsa",
        "id_ecdsa",
        "id_ed25519",
        ".netrc",
        ".npmrc",
    ];
    environment && !example.iter().any(|end| name.ends_with(end))
        || keys.contains(&name.as_str())
        || [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks"]
            .iter()
            .any(|end| name.ends_with(end))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_new_repository_starts_on_main_without_what_tools_left() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path();
        fs::create_dir(root.join("node_modules")).expect("mkdir");
        fs::write(root.join("node_modules/a.js"), "a\n").expect("write");
        fs::write(root.join(".env"), "KEY=1\n").expect("write");
        fs::write(root.join("app.js"), "app\n").expect("write");
        let names = best_ignored(root);
        assert_eq!(names, ["node_modules/", ".env"]);
        init(root).expect("init");
        let names: Vec<String> = names.into_iter().map(str::to_owned).collect();
        ignore(root, &names).expect("ignore");
        let status = crate::status(root).expect("status");
        let told = git(root, &["config", "--get", "init.defaultBranch"], &[0, 1]);
        if told.expect("config").stdout.is_empty() {
            assert_eq!(status.branch.as_deref(), Some("main"));
        }
        let left: Vec<_> = status.changes.iter().map(|it| it.path.clone()).collect();
        assert_eq!(left, [".gitignore", "app.js"].map(std::path::PathBuf::from));
        assert_eq!(best_ignored(root), Vec::<&str>::new(), "has one now");
        ignore(root, &["more".to_owned()]).expect("ignore");
        let text = fs::read_to_string(root.join(".gitignore")).expect("read");
        assert_eq!(text, "node_modules/\n.env\nmore\n");
    }

    #[test]
    fn files_of_secrets_are_told_by_their_names() {
        let secret = |name: &str| holds_secrets(Path::new(name));
        for name in [".env", "api/.env.local", "certs/Server.PEM", "id_ed25519"] {
            assert!(secret(name), "{name}");
        }
        for name in [".env.example", ".envrc", "id_rsa.pub", "key.rs", "a.txt"] {
            assert!(!secret(name), "{name}");
        }
    }
}
