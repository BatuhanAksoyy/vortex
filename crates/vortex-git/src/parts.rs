//! A part of one file's change, to stage, unstage or discard it on its own:
//! a hunk of its patch, or some of the lines.

use std::path::Path;

use anyhow::Context as _;

use crate::{git, write::git_fed};

/// The version of a file a line is in: before the change or after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    Old,
    New,
}

/// A line of a patch, by its number from 1 in one version of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub version: Version,
    pub line: usize,
}

/// Which changed lines are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// All of the hunk with this index.
    Hunk(usize),
    /// Those from one line to another, both taken; between two lines of one
    /// version, those of that version alone.
    Lines(Spot, Spot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartAct {
    /// From the working tree into the index.
    Stage,
    /// Out of the index.
    Unstage,
    /// Out of the working tree.
    Discard,
}

/// The patch of one file whose lines can be taken apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePatch {
    /// The lines that name the file.
    head: String,
    hunks: Vec<Hunk>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hunk {
    /// Lines of each version before the hunk.
    before: [usize; 2],
    lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    kind: LineKind,
    /// Its number in the old and the new version, from 1.
    numbers: [Option<usize>; 2],
    /// Without the sign before it, with its line break.
    text: String,
    /// The file ends with it, without a line break.
    unterminated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineKind {
    Kept,
    Removed,
    Added,
}

impl Line {
    fn is_at(&self, spot: Spot) -> bool {
        self.numbers[usize::from(spot.version == Version::New)] == Some(spot.line)
    }
}

impl FilePatch {
    /// Reads the patch of one file; `None` when its change goes only whole:
    /// a new, deleted, renamed or binary file, a link, or one whose text
    /// is not UTF-8.
    #[must_use]
    pub fn parse(patch: &str) -> Option<Self> {
        // Read with what is not UTF-8 replaced, so it would go back wrong.
        if patch.contains(char::REPLACEMENT_CHARACTER) {
            return None;
        }
        let mut lines = patch.split_inclusive('\n').peekable();
        let mut head = String::new();
        while let Some(line) = lines.next_if(|line| !line.starts_with("@@ ")) {
            if goes_whole(line) {
                return None;
            }
            if ["diff --git ", "--- ", "+++ "]
                .iter()
                .any(|name| line.starts_with(name))
            {
                head.push_str(line);
            }
        }
        let mut hunks: Vec<Hunk> = Vec::new();
        for line in lines {
            if line.starts_with("@@ ") {
                hunks.push(Hunk::starting(line)?);
            } else {
                hunks.last_mut()?.push(line)?;
            }
        }
        (!hunks.is_empty()).then_some(Self { head, hunks })
    }

    /// The first changed line of each hunk.
    #[must_use]
    pub fn hunks(&self) -> Vec<Spot> {
        let first = |hunk: &Hunk| {
            let line = hunk.lines.iter().find(|line| line.kind != LineKind::Kept)?;
            let [old, new] = line.numbers;
            let old = old.map(|line| (Version::Old, line));
            let (version, line) = new.map(|line| (Version::New, line)).or(old)?;
            Some(Spot { version, line })
        };
        self.hunks.iter().filter_map(first).collect()
    }

    /// How many changed lines `part` takes.
    #[must_use]
    pub fn count(&self, part: Part) -> usize {
        self.taken(part)
            .into_iter()
            .flatten()
            .filter(|it| *it)
            .count()
    }

    /// For each hunk, which of its lines `part` takes.
    fn taken(&self, part: Part) -> Vec<Vec<bool>> {
        let all = self.hunks.iter().flat_map(|hunk| &hunk.lines);
        let bounds = match part {
            Part::Hunk(_) => None,
            Part::Lines(from, to) => {
                let from = all.clone().position(|line| line.is_at(from));
                let to = all.clone().position(|line| line.is_at(to));
                from.zip(to).map(|(from, to)| from.min(to)..=from.max(to))
            }
        };
        let one = match part {
            Part::Lines(from, to) if from.version == to.version => Some(from.version),
            _ => None,
        };
        let mut at = 0;
        let hunks = self.hunks.iter().enumerate();
        hunks
            .map(|(ix, hunk)| {
                let lines = hunk.lines.iter().map(|line| {
                    let within = match part {
                        Part::Hunk(hunk) => hunk == ix,
                        Part::Lines(..) => bounds.as_ref().is_some_and(|it| it.contains(&at)),
                    };
                    at += 1;
                    within
                        && match line.kind {
                            LineKind::Kept => false,
                            LineKind::Removed => one != Some(Version::New),
                            LineKind::Added => one != Some(Version::Old),
                        }
                });
                lines.collect()
            })
            .collect()
    }

    /// A patch that makes only the changes `part` takes; `None` when it
    /// takes none, or not enough of them for a file to end as it does.
    /// Taken back (`undone`), it is read from the new version's side.
    fn only(&self, part: Part, undone: bool) -> Option<String> {
        let mut patch = self.head.clone();
        // How much longer the version made is than the one it is made from.
        let mut grown = 0_isize;
        let mut any = false;
        for (hunk, taken) in self.hunks.iter().zip(self.taken(part)) {
            if !taken.contains(&true) {
                continue;
            }
            any = true;
            let lines = hunk.only(&taken, undone);
            let [old, new] = [LineKind::Added, LineKind::Removed]
                .map(|other| lines.iter().filter(|line| line.kind != other).count());
            let by = isize::try_from(new).ok()? - isize::try_from(old).ok()?;
            let before = if undone {
                [hunk.before[1].checked_add_signed(-grown)?, hunk.before[1]]
            } else {
                [hunk.before[0], hunk.before[0].checked_add_signed(grown)?]
            };
            grown += by;
            let (old, new) = (range(before[0], old), range(before[1], new));
            patch.push_str(&["@@ -", &old, " +", &new, " @@\n"].concat());
            write_lines(&mut patch, &lines)?;
        }
        any.then_some(patch)
    }
}

/// A header line of a change that cannot be taken apart.
fn goes_whole(line: &str) -> bool {
    let line = line.trim_end();
    let mode_of_no_file = |line: &str| line.ends_with(" 120000") || line.ends_with(" 160000");
    [
        "new file",
        "deleted file",
        "rename ",
        "copy ",
        "Binary ",
        "GIT binary",
    ]
    .iter()
    .any(|start| line.starts_with(start))
        || line.starts_with("index ") && mode_of_no_file(line)
}

/// `3,2` for two lines after two others.
fn range(before: usize, count: usize) -> String {
    let start = if count == 0 { before } else { before + 1 };
    format!("{start},{count}")
}

fn write_lines(patch: &mut String, lines: &[Line]) -> Option<()> {
    let last = |other| lines.iter().rposition(|line| line.kind != other);
    let ends = [last(LineKind::Added), last(LineKind::Removed)];
    for (at, line) in lines.iter().enumerate() {
        let sign = match line.kind {
            LineKind::Kept => ' ',
            LineKind::Removed => '-',
            LineKind::Added => '+',
        };
        patch.push(sign);
        patch.push_str(&line.text);
        if line.unterminated {
            let ended = match line.kind {
                LineKind::Kept => ends == [Some(at); 2],
                LineKind::Removed => ends[0] == Some(at),
                LineKind::Added => ends[1] == Some(at),
            };
            // More lines would follow a line that has no end.
            ended.then_some(())?;
            patch.push_str("\\ No newline at end of file\n");
        }
    }
    Some(())
}

impl Hunk {
    /// `@@ -1,3 +1,4 @@ fn name()`.
    fn starting(line: &str) -> Option<Self> {
        let mut words = line.split(' ').skip(1);
        let mut before = |sign: char| {
            let range = words.next()?.strip_prefix(sign)?;
            let (start, count) = range.split_once(',').unwrap_or((range, "1"));
            let start: usize = start.parse().ok()?;
            // With no lines of its own, it names the one before it.
            if count == "0" {
                Some(start)
            } else {
                start.checked_sub(1)
            }
        };
        Some(Self {
            before: [before('-')?, before('+')?],
            lines: Vec::new(),
        })
    }

    fn push(&mut self, line: &str) -> Option<()> {
        if line.starts_with('\\') {
            self.lines.last_mut()?.unterminated = true;
            return Some(());
        }
        let kind = match line.chars().next()? {
            ' ' => LineKind::Kept,
            '-' => LineKind::Removed,
            '+' => LineKind::Added,
            _ => return None,
        };
        let other = [LineKind::Added, LineKind::Removed];
        let numbers = [0, 1].map(|version| {
            let of_it = self.lines.iter().filter(|it| it.kind != other[version]);
            let count = of_it.count();
            (kind != other[version]).then_some(self.before[version] + count + 1)
        });
        self.lines.push(Line {
            kind,
            numbers,
            text: line.get(1..)?.to_owned(),
            unterminated: false,
        });
        Some(())
    }

    /// The lines with only the changes `taken`: the others stay as they are
    /// in the version the patch is made for.
    fn only(&self, taken: &[bool], undone: bool) -> Vec<Line> {
        let there = if undone {
            LineKind::Added
        } else {
            LineKind::Removed
        };
        let lines = self.lines.iter().zip(taken);
        lines
            .filter(|(line, taken)| **taken || [LineKind::Kept, there].contains(&line.kind))
            .map(|(line, taken)| Line {
                kind: if *taken { line.kind } else { LineKind::Kept },
                ..line.clone()
            })
            .collect()
    }
}

/// Stages, unstages or discards `part` of the change `patch` shows, in the
/// repository at `root`. For a file changed since the patch was read, git
/// refuses.
///
/// # Errors
/// When the part cannot go on its own, or `git` cannot run or refuses.
pub fn apply_part(root: &Path, patch: &FilePatch, part: Part, act: PartAct) -> anyhow::Result<()> {
    let undone = act != PartAct::Stage;
    let only = patch
        .only(part, undone)
        .context("These lines cannot go without the lines around them. Pick more of them.")?;
    // A user's `diff.context` may leave a patch without lines around it,
    // which git else refuses.
    let mut args = vec!["apply", "--whitespace=nowarn", "--unidiff-zero"];
    if act != PartAct::Discard {
        args.push("--cached");
    }
    if undone {
        args.push("--reverse");
    }
    args.push("-");
    git_fed(root, &args, only.as_bytes())
        .map(drop)
        .context("The file has changed since. Look at it again, then try once more.")
}

/// Puts the files of `changes` back as they are in the index.
///
/// # Errors
/// When `git` cannot run or fails.
pub fn discard(root: &Path, changes: &[crate::Change]) -> anyhow::Result<()> {
    let paths = crate::write::paths(changes);
    let mut args = vec!["checkout", "--quiet", "--"];
    args.extend(paths.iter().map(String::as_str));
    git(root, &args, &[0]).map(drop)
}

#[cfg(test)]
mod tests;
