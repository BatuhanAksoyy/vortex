//! The project's rules. Codex reads them from `AGENTS.md` alone, so in a
//! project that keeps them for Claude they would not hold with it. Vortex has
//! it read `CLAUDE.md` where there is no `AGENTS.md`, unless the user's own
//! configuration says what else to read.

use std::path::Path;

/// Codex's setting, a list of file names tried in each folder after its own.
pub(crate) const SETTING: &str = "project_doc_fallback_filenames";
pub(crate) const CLAUDES: &str = "CLAUDE.md";

/// Whether neither configuration file names the setting: the one in `home`,
/// Codex's folder, or the one of the project in `cwd`.
pub(crate) fn are_unset(home: Option<&Path>, cwd: &Path) -> bool {
    let own = home.map(|home| home.join("config.toml"));
    let project = cwd.join(".codex").join("config.toml");
    let files = own.into_iter().chain([project]);
    !files
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .any(|text| text.contains(SETTING))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_choice_is_left_alone() {
        let (home, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        assert!(are_unset(Some(home.path()), project.path()));
        assert!(are_unset(None, project.path()));
        let written = format!("model = \"x\"\n{SETTING} = [\"RULES.md\"]\n");
        std::fs::write(home.path().join("config.toml"), &written).unwrap();
        assert!(!are_unset(Some(home.path()), project.path()));
        std::fs::create_dir(project.path().join(".codex")).unwrap();
        std::fs::write(project.path().join(".codex/config.toml"), written).unwrap();
        assert!(!are_unset(None, project.path()));
    }
}
