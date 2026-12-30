//! The commits behind the branches, and what each changed.

use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use crate::git;

/// Between fields and after each commit; neither is in a commit's text.
const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    /// The first is the one the commit was made on; a merge has more.
    pub parents: Vec<String>,
    /// The branches and tags pointing at it.
    pub refs: Vec<String>,
    pub subject: String,
    /// The rest of the message, without the blank line after the subject.
    pub body: String,
    pub author: String,
    pub email: String,
    pub time: SystemTime,
    /// When it was made, in the reader's time zone, ready to show.
    pub date: String,
}

impl Commit {
    #[must_use]
    pub fn short_id(&self) -> &str {
        self.id.get(..7).unwrap_or(&self.id)
    }
}

/// The newest `most` commits of the checked-out branch, of what it tracks and
/// of the other local ones, each after every commit made on it; none in a repository without
/// commits.
///
/// # Errors
/// When `git` cannot run or `root` is not in a repository.
pub fn log(root: &Path, most: usize) -> anyhow::Result<Vec<Commit>> {
    let count = format!("--max-count={most}");
    let format = format!(
        "--format=%H{FIELD}%P{FIELD}%an{FIELD}%ae{FIELD}%at{FIELD}%ad{FIELD}%D{FIELD}%s{FIELD}%b{RECORD}"
    );
    let args = [
        "log",
        "--no-color",
        // `log.showSignature` would put gpg's words among the fields.
        "--no-show-signature",
        // Git for Windows' strftime has no `%-d`; the zero goes in `day`.
        "--date=format-local:%b %d, %Y, %H:%M",
        // Children before parents, which the graph's lanes need.
        "--date-order",
        "--decorate-refs=refs/heads",
        "--decorate-refs=refs/remotes",
        "--decorate-refs=refs/tags",
        &count,
        &format,
        // Before the first commit there is no `HEAD` yet.
        "--ignore-missing",
        "HEAD",
        "--branches",
    ];
    let mut args = args.to_vec();
    // What was fetched and waits to be pulled. A branch that tracks none
    // makes git fail.
    let tracked = ["rev-parse", "--verify", "--quiet", "@{upstream}"];
    let tracked = git(root, &tracked, &[0, 1, 128])?;
    if tracked.status.success() {
        args.push("@{upstream}");
    }
    // 128 is also what git exits with before the first commit.
    let output = git(root, &args, &[0, 128])?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        if message.contains("does not have any commits") {
            return Ok(Vec::new());
        }
        anyhow::bail!("git log failed: {}", message.trim());
    }
    Ok(parse(&String::from_utf8_lossy(&output.stdout)))
}

/// What commit `id` changed, against its first parent, as a patch.
///
/// # Errors
/// When `git` cannot run or there is no such commit.
pub fn show(root: &Path, id: &str) -> anyhow::Result<String> {
    let args = [
        "show",
        "--format=",
        "--no-color",
        "--no-show-signature",
        "--no-ext-diff",
        "--no-textconv",
        "--find-renames",
        "--diff-merges=first-parent",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        id,
        "--",
    ];
    let output = git(root, &args, &[0])?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// How much a commit changed, against its first parent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stat {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}

/// The files and lines commit `id` changed. A file git takes for binary has
/// no lines to count but is one of the files.
///
/// # Errors
/// When `git` cannot run or there is no such commit.
pub fn stat(root: &Path, id: &str) -> anyhow::Result<Stat> {
    let args = [
        "show",
        "--numstat",
        "--format=",
        "--no-show-signature",
        "--no-ext-diff",
        "--find-renames",
        "--diff-merges=first-parent",
        id,
        "--",
    ];
    let output = git(root, &args, &[0])?;
    Ok(parse_stat(&String::from_utf8_lossy(&output.stdout)))
}

fn parse_stat(text: &str) -> Stat {
    text.lines().fold(Stat::default(), |stat, line| {
        let mut columns = line.split('\t');
        let (Some(added), Some(removed)) = (columns.next(), columns.next()) else {
            return stat;
        };
        Stat {
            files: stat.files + 1,
            added: stat.added + added.parse().unwrap_or(0),
            removed: stat.removed + removed.parse().unwrap_or(0),
        }
    })
}

fn parse(text: &str) -> Vec<Commit> {
    text.split(RECORD)
        .filter_map(|record| {
            let mut fields = record.trim_start_matches('\n').split(FIELD);
            let id = fields.next().filter(|id| !id.is_empty())?.to_owned();
            let parents = fields.next()?.split_whitespace().map(str::to_owned);
            let author = fields.next()?.to_owned();
            let email = fields.next()?.to_owned();
            let seconds = fields.next()?.parse().ok()?;
            let date = day(fields.next()?);
            let refs = refs(fields.next()?);
            let subject = fields.next()?.to_owned();
            let body = fields.next()?.trim().to_owned();
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
            Some(Commit {
                id,
                parents: parents.collect(),
                refs,
                subject,
                body,
                author,
                email,
                time,
                date,
            })
        })
        .collect()
}

/// `Jan 01, 1970, 00:01` as `Jan 1, 1970, 00:01`.
fn day(date: &str) -> String {
    match date.split_once(" 0") {
        Some((month, rest)) if month.len() == 3 => format!("{month} {rest}"),
        _ => date.to_owned(),
    }
}

/// `HEAD -> main, origin/main, tag: v1` as `main`, `origin/main`, `v1`.
fn refs(decorations: &str) -> Vec<String> {
    decorations
        .split(", ")
        .filter(|name| !name.is_empty())
        .map(|name| {
            let name = name.strip_prefix("HEAD -> ").unwrap_or(name);
            name.strip_prefix("tag: ").unwrap_or(name).to_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_read_field_by_field() {
        let text = "abcdef123\u{1f}p1 p2\u{1f}Ada\u{1f}ada@example.com\u{1f}60\u{1f}Jan 1, 1970, 00:01\u{1f}HEAD -> main, tag: v1\u{1f}Fix \
                    it\u{1f}Because.\n\u{1e}\nfff\u{1f}\u{1f}Bo\u{1f}\u{1f}0\u{1f}\u{1f}\u{1f}a\u{1f}b\u{1f}\u{1e}\n";
        let commits = parse(text);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].short_id(), "abcdef1");
        assert_eq!(commits[0].parents, ["p1", "p2"]);
        assert_eq!(commits[0].refs, ["main", "v1"]);
        assert_eq!(commits[0].subject, "Fix it");
        assert_eq!(commits[0].body, "Because.");
        assert_eq!(commits[0].email, "ada@example.com");
        assert_eq!(commits[0].date, "Jan 1, 1970, 00:01");
        assert_eq!(day("Dec 10, 2026, 09:05"), "Dec 10, 2026, 09:05");
        assert!(commits[1].parents.is_empty() && commits[1].refs.is_empty());
        assert_eq!(
            commits[0].time,
            SystemTime::UNIX_EPOCH + Duration::from_secs(60)
        );
        assert_eq!(commits[1].subject, "a");
        assert_eq!(commits[1].body, "b");
    }

    #[test]
    fn a_stat_sums_the_lines_and_counts_binary_files() {
        let stat = parse_stat("3\t1\tsrc/a.rs\n-\t-\timg.png\n0\t4\told.txt\n");
        assert_eq!(
            stat,
            Stat {
                files: 3,
                added: 3,
                removed: 5
            }
        );
        assert_eq!(parse_stat(""), Stat::default());
    }
}
