//! The user's own kinds of subagents: Markdown files in `.claude/agents`,
//! whose front matter says what each is called, when to use it, its tools
//! and its model. Claude Code reads them as a session starts.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::Context as _;
use serde::Deserialize;
use vortex_agent::{AgentType, TypeSource};

/// What Claude Code takes for the chat's own model.
const SAME: &str = "inherit";
const FENCE: &str = "---";

/// A kind as the CLI lists it when it starts, its own among them.
#[derive(Deserialize)]
pub(crate) struct WireType {
    name: String,
    #[serde(default)]
    description: String,
    model: Option<String>,
}

impl WireType {
    pub(crate) fn kind(self) -> AgentType {
        AgentType {
            name: self.name,
            description: self.description.trim().to_owned(),
            model: self.model.filter(|model| model != SAME),
            ..AgentType::default()
        }
    }
}

/// The kinds a session in `cwd` finds: the project's, from `cwd` up to the
/// top of its repository, then the user's under `config`. A name taken
/// before is not taken again, as Claude Code has it.
pub(crate) fn find(cwd: &Path, config: Option<&Path>) -> Vec<AgentType> {
    let top = |folder: &&Path| !folder.join(".git").exists();
    let below = cwd.ancestors().take_while(top).count();
    let own = config.map(|config| (config.join("agents"), TypeSource::User));
    let folders = cwd
        .ancestors()
        .take(below + 1)
        .map(|folder| folder.join(".claude"))
        // In the home folder both are one.
        .filter(|folder| Some(folder.as_path()) != config)
        .map(|folder| (folder.join("agents"), TypeSource::Project))
        .chain(own);
    let mut found: Vec<AgentType> = Vec::new();
    for (folder, source) in folders {
        for file in markdown_in(&folder) {
            let read = fs::read_to_string(&file).ok();
            let Some(kind) = read.and_then(|text| parse(&text)) else {
                continue;
            };
            if found.iter().all(|other| other.name != kind.name) {
                found.push(AgentType {
                    source,
                    file: Some(file),
                    ..kind
                });
            }
        }
    }
    found.sort_by(|one, other| (one.source, &one.name).cmp(&(other.source, &other.name)));
    found
}

/// The Markdown files in `folder` and the folders below it.
fn markdown_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    let files = paths.into_iter().flat_map(|path| {
        // Not through links, which could lead round in a circle.
        if path.is_dir() && !path.is_symlink() {
            markdown_in(&path)
        } else {
            vec![path]
        }
    });
    files
        .filter(|path| path.extension().is_some_and(|it| it == "md"))
        .collect()
}

/// The front matter of `text`, line by line, and where its last fence is.
fn front(text: &str) -> Option<(Vec<&str>, usize)> {
    let mut lines = text.lines();
    if lines.next()?.trim_end() != FENCE {
        return None;
    }
    let inside: Vec<&str> = lines.take_while(|line| line.trim_end() != FENCE).collect();
    let end = inside.len() + 1;
    (text.lines().count() > end).then_some((inside, end))
}

fn parse(text: &str) -> Option<AgentType> {
    let (lines, _) = front(text)?;
    let model = value(&lines, "model").filter(|model| model != SAME);
    Some(AgentType {
        name: value(&lines, "name")?,
        description: value(&lines, "description").unwrap_or_default(),
        model,
        tools: list(&lines, "tools"),
        source: TypeSource::default(),
        file: None,
    })
}

/// The lines that belong to `key`: what stands after its colon, and the
/// ones set in below it.
fn lines_of<'a>(lines: &[&'a str], key: &str) -> Option<(&'a str, Vec<&'a str>)> {
    let at = lines.iter().position(|line| {
        let rest = line.strip_prefix(key);
        rest.is_some_and(|rest| rest.trim_start().starts_with(':'))
    })?;
    let (_, first) = lines[at].split_once(':')?;
    let set_in = |line: &&&str| line.is_empty() || line.starts_with([' ', '\t', '-']);
    let below = lines[at + 1..].iter().take_while(set_in);
    Some((first.trim(), below.map(|line| line.trim()).collect()))
}

/// The text of `key`; one over several lines is read as one line.
fn value(lines: &[&str], key: &str) -> Option<String> {
    let (first, below) = lines_of(lines, key)?;
    let folded = first.starts_with(['>', '|']);
    let first = if folded { "" } else { unquoted(first) };
    let said: Vec<&str> = [first].into_iter().chain(below).collect();
    let said = said.join(" ").trim().to_owned();
    (!said.is_empty()).then_some(said)
}

/// The names in `key`, set out with commas, in brackets or one to a line.
fn list(lines: &[&str], key: &str) -> Vec<String> {
    let Some((first, below)) = lines_of(lines, key) else {
        return Vec::new();
    };
    let first = first.trim_start_matches('[').trim_end_matches(']');
    let below = below.iter().map(|line| line.trim_start_matches('-'));
    let names = first.split(',').chain(below);
    let names = names.map(|name| unquoted(name.trim()));
    names
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn unquoted(text: &str) -> &str {
    let within = |quote: char| text.strip_prefix(quote)?.strip_suffix(quote);
    within('"').or_else(|| within('\'')).unwrap_or(text)
}

/// Has the kind in `file` run on `model`, or with `None` on the chat's.
pub(crate) fn set_model(file: &Path, model: Option<&str>) -> anyhow::Result<()> {
    let shown = file.display();
    let text = fs::read_to_string(file).with_context(|| format!("cannot read {shown}"))?;
    let changed = with_model(&text, model.unwrap_or(SAME));
    let changed = changed.with_context(|| format!("{shown} does not start with front matter"))?;
    fs::write(file, changed).with_context(|| format!("cannot write {shown}"))
}

/// `text` with `model` in its front matter and the rest as it was.
fn with_model(text: &str, model: &str) -> Option<String> {
    let (inside, end) = front(text)?;
    let taken = inside.iter().position(|line| line.starts_with("model:"));
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let ending = if lines[0].ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let line = format!("model: {model}{ending}");
    match taken {
        Some(at) => lines[at + 1] = &line,
        None => lines.insert(end, &line),
    }
    Some(lines.concat())
}

/// Makes the file of a new kind called `name` for the project of `cwd`,
/// for the user to fill in.
pub(crate) fn make(cwd: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let plain =
        |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-';
    anyhow::ensure!(
        !name.is_empty() && name.chars().all(plain),
        "Use small letters, digits and hyphens, such as code-reviewer."
    );
    let folder = cwd.join(".claude").join("agents");
    fs::create_dir_all(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let file = folder.join(format!("{name}.md"));
    anyhow::ensure!(!file.exists(), "There is a type of this name already.");
    let text = format!(
        "---\nname: {name}\ndescription: When the agent is to hand work to this one.\n---\n\n\
         What it is to do, and how.\n"
    );
    fs::write(&file, text).with_context(|| format!("cannot write {}", file.display()))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REVIEWER: &str = "---\nname: reviewer\ndescription: \"Reviews: a change\"\ntools: Read, Grep\nmodel: haiku\n---\nYou review.\n";

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn the_projects_come_first_and_keep_their_names() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, config) = (dir.path().join("repo"), dir.path().join("config"));
        let cwd = repo.join("web/src");
        fs::create_dir_all(&cwd).unwrap();
        fs::create_dir(repo.join(".git")).unwrap();
        write(&repo.join(".claude/agents/checks/reviewer.md"), REVIEWER);
        write(&repo.join(".claude/agents/notes.txt"), REVIEWER);
        let mine = "---\nname: mine\ndescription: >\n  Mine, over\n  two lines.\nmodel: inherit\ntools:\n  - Bash\n  - Read\n---\n";
        write(&config.join("agents/mine.md"), mine);
        write(&config.join("agents/reviewer.md"), REVIEWER);
        write(&dir.path().join(".claude/agents/outside.md"), mine);

        let found = find(&cwd, Some(&config));
        let [reviewer, mine] = &found[..] else {
            panic!("{found:#?}");
        };
        assert_eq!(reviewer.source, TypeSource::Project);
        assert_eq!(reviewer.description, "Reviews: a change");
        assert_eq!(reviewer.model.as_deref(), Some("haiku"));
        assert_eq!(reviewer.tools, ["Read", "Grep"]);
        assert_eq!(mine.source, TypeSource::User);
        assert_eq!(mine.description, "Mine, over two lines.");
        assert_eq!(
            (&mine.model, &mine.tools[..]),
            (&None, &["Bash".to_owned(), "Read".to_owned()][..])
        );
    }

    #[test]
    fn a_model_is_written_and_the_rest_stays() {
        let sonnet = with_model(REVIEWER, "sonnet").unwrap();
        assert_eq!(sonnet, REVIEWER.replace("haiku", "sonnet"));
        let without = "---\r\nname: x\r\n---\r\nBody\r\nmodel: no\r\n";
        let with = with_model(without, SAME).unwrap();
        assert_eq!(
            with,
            "---\r\nname: x\r\nmodel: inherit\r\n---\r\nBody\r\nmodel: no\r\n"
        );
        assert_eq!(with_model("model: x\n", SAME), None);
        assert_eq!(with_model("---\nname: x\n", SAME), None, "never closed");
    }

    #[test]
    fn a_new_kind_is_one_vortex_reads_and_takes_no_ones_place() {
        let dir = tempfile::tempdir().unwrap();
        let file = make(dir.path(), "code-reviewer").unwrap();
        let read = parse(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(read.name, "code-reviewer");
        assert!(make(dir.path(), "code-reviewer").is_err());
        assert!(make(dir.path(), "../x").is_err());
    }
}
