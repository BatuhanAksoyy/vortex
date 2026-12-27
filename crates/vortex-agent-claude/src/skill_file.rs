//! Where a skill's own file is, to open it: Claude Code lists a skill by
//! name and source only.

use std::path::{Path, PathBuf};

use vortex_agent::Skill;

/// The file of `skill` as a session in `cwd` finds it: the project's, from
/// `cwd` up to the top of its repository, or the user's own under `config`.
/// `None` for one that came with a plugin or the program.
pub(crate) fn find(cwd: &Path, config: Option<&Path>, skill: &Skill) -> Option<PathBuf> {
    match skill.source.as_str() {
        "project" => {
            let top = |folder: &&Path| !folder.join(".git").exists();
            let below = cwd.ancestors().take_while(top).count();
            let mut folders = cwd.ancestors().take(below + 1);
            folders.find_map(|folder| within(&folder.join(".claude"), &skill.name))
        }
        "user" => within(config?, &skill.name),
        _ => None,
    }
}

/// A skill's folder holds its file; a command of old is a file alone.
fn within(settings: &Path, name: &str) -> Option<PathBuf> {
    let skill = settings.join("skills").join(name).join("SKILL.md");
    let command = settings.join("commands").join(format!("{name}.md"));
    // A name with a path in it would lead elsewhere.
    let plain = !name.contains(['/', '\\']) && name != "..";
    [skill, command]
        .into_iter()
        .find(|path| plain && path.is_file())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use vortex_agent::SkillState;

    use super::*;

    fn skill(name: &str, source: &str) -> Skill {
        Skill {
            name: name.into(),
            display_name: name.into(),
            description: String::new(),
            source: source.into(),
            tokens: 0,
            state: SkillState::On,
            locked_by: None,
            advertised: true,
        }
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "---\nname: x\n---\n").unwrap();
    }

    #[test]
    fn a_projects_skill_is_found_up_to_the_repositorys_top() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("repo");
        let (cwd, file) = (
            top.join("web/src"),
            top.join(".claude/skills/deploy/SKILL.md"),
        );
        fs::create_dir_all(&cwd).unwrap();
        fs::create_dir(top.join(".git")).unwrap();
        write(&file);
        write(&dir.path().join(".claude/skills/outside/SKILL.md"));
        assert_eq!(find(&cwd, None, &skill("deploy", "project")), Some(file));
        assert_eq!(find(&cwd, None, &skill("outside", "project")), None);
        assert_eq!(
            find(&cwd, None, &skill("../skills/deploy", "project")),
            None
        );
    }

    #[test]
    fn a_users_command_counts_and_a_plugins_skill_has_no_file_here() {
        let config = tempfile::tempdir().unwrap();
        let file = config.path().join("commands/note.md");
        write(&file);
        let config = Some(config.path());
        let cwd = Path::new("/nowhere");
        assert_eq!(find(cwd, config, &skill("note", "user")), Some(file));
        assert_eq!(find(cwd, config, &skill("note", "plugin")), None);
    }
}
