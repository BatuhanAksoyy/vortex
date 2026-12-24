//! What a call changes in files: the patch a model writes, and the texts
//! before and after that an agent gives with a request and a result.

use std::{path::Path, time::Duration};

use serde_json::{Value, json};
use similar::{ChangeTag, TextDiff};
use vortex_agent::Hunk;

use crate::content;

/// Unchanged lines told on each side of a change, as `git diff` does.
const CONTEXT: usize = 3;
/// A large file past it is told less exactly rather than hold up the session.
const TIME_LIMIT: Duration = Duration::from_millis(200);

/// What a patch does to one file.
#[derive(Debug, PartialEq, Eq)]
pub struct Section<'a> {
    action: Action,
    file: &'a str,
    moved_to: Option<&'a str>,
    lines: Vec<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Add,
    Update,
    Delete,
}

/// The files of a patch in the form GPT models write, `*** Begin Patch`.
#[must_use]
pub fn sections(patch: &str) -> Vec<Section<'_>> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    for line in patch.lines() {
        let begins = [
            ("*** Add File: ", Action::Add),
            ("*** Update File: ", Action::Update),
            ("*** Delete File: ", Action::Delete),
        ];
        let begins = begins.into_iter();
        let mut begun =
            begins.filter_map(|(head, action)| Some((action, line.strip_prefix(head)?)));
        if let Some((action, file)) = begun.next() {
            sections.push(Section {
                action,
                file,
                moved_to: None,
                lines: Vec::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            if let Some(to) = line.strip_prefix("*** Move to: ") {
                section.moved_to = Some(to);
            } else if !line.starts_with("*** ") {
                section.lines.push(line);
            }
        }
    }
    sections
}

impl Section<'_> {
    /// The change as a call of a tool that does just that; `files` are the
    /// whole paths the patch works on.
    #[must_use]
    pub fn as_call(&self, files: &[String]) -> (&'static str, Value) {
        let whole = |file: &str| {
            let whole = files.iter().find(|path| Path::new(path).ends_with(file));
            whole.cloned().unwrap_or_else(|| file.to_owned())
        };
        let file = whole(self.file);
        match self.action {
            Action::Add => {
                let lines = self.lines.iter().filter_map(|line| line.strip_prefix('+'));
                let text = lines.collect::<Vec<_>>().join("\n");
                let input = json!({ "file_path": file, "content": text, "new_file": true });
                ("Write", input)
            }
            Action::Delete => ("Delete", json!({ "file_path": file })),
            Action::Update => {
                let mut input = json!({ "file_path": file, "patch": self.lines.join("\n") });
                if let Some(to) = self.moved_to {
                    input["moved_to"] = to.into();
                }
                ("Edit", input)
            }
        }
    }

    /// The file as it is called once the patch is in.
    #[must_use]
    pub fn ends_as(&self) -> &str {
        self.moved_to.unwrap_or(self.file)
    }
}

/// The id of a patch's change of its file number `index`, which has a row of
/// its own.
#[must_use]
pub fn part_id(call: &str, index: usize) -> String {
    match index {
        0 => call.to_owned(),
        index => format!("{call}#{index}"),
    }
}

/// A file's text before and after a call.
#[derive(Clone, Copy, Debug)]
pub struct Texts<'a> {
    pub file: &'a str,
    /// `None` for a file that was not there.
    pub old: Option<&'a str>,
    pub new: &'a str,
}

/// The texts the content of a call or a request holds.
#[must_use]
pub fn texts(update: &Value) -> Vec<Texts<'_>> {
    let parts = content::array(&update["content"]).iter();
    parts
        .filter(|part| part["type"] == "diff")
        .filter_map(|part| {
            Some(Texts {
                file: part["path"].as_str()?,
                old: part["oldText"].as_str(),
                new: part["newText"].as_str().unwrap_or_default(),
            })
        })
        .collect()
}

impl Texts<'_> {
    /// The change as a call of a tool that does just that. `deletes` says
    /// that a file left without text is one that goes.
    #[must_use]
    pub fn as_call(&self, deletes: bool) -> (&'static str, Value) {
        let file = self.file;
        match self.old {
            None => {
                let input = json!({ "file_path": file, "content": self.new, "new_file": true });
                ("Write", input)
            }
            Some(old) if deletes && self.new.is_empty() => {
                ("Delete", json!({ "file_path": file, "content": old }))
            }
            Some(_) => {
                let patch: Vec<String> = self.hunks().iter().map(marked).collect();
                let input = json!({ "file_path": file, "patch": patch.join("\n") });
                ("Edit", input)
            }
        }
    }

    /// Where the texts differ; none for a file that is new.
    #[must_use]
    pub fn hunks(&self) -> Vec<Hunk> {
        let Some(old) = self.old else {
            return Vec::new();
        };
        let old: Vec<&str> = old.lines().collect();
        let new: Vec<&str> = self.new.lines().collect();
        let diff = TextDiff::configure()
            .timeout(TIME_LIMIT)
            .diff_slices(&old, &new);
        let groups = diff.grouped_ops(CONTEXT);
        let hunks = groups.iter().filter_map(|ops| {
            let first = ops.first()?;
            let changes = ops.iter().flat_map(|op| diff.iter_changes(op));
            let lines = changes.map(|change| {
                let mark = match change.tag() {
                    ChangeTag::Equal => ' ',
                    ChangeTag::Insert => '+',
                    ChangeTag::Delete => '-',
                };
                format!("{mark}{}", change.value())
            });
            Some(Hunk {
                old_start: first.old_range().start + 1,
                new_start: first.new_range().start + 1,
                lines: lines.collect(),
            })
        });
        hunks.collect()
    }
}

fn marked(hunk: &Hunk) -> String {
    let head = format!("@@ -{} +{} @@", hunk.old_start, hunk.new_start);
    let lines = std::iter::once(head).chain(hunk.lines.iter().cloned());
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "*** Begin Patch\n*** Update File: a.js\n@@\n-let a = 1;\n+let a = 2;\n\
        *** Add File: new.js\n+one\n+two\n*** Delete File: old.md\n*** Update File: c.js\n\
        *** Move to: d.js\n@@\n-x\n+y\n*** End Patch\n";

    #[test]
    fn a_patch_is_a_call_for_each_file() {
        let files = ["/work/a.js", "/work/new.js", "/work/old.md"].map(str::to_owned);
        let calls: Vec<_> = sections(PATCH)
            .iter()
            .map(|section| section.as_call(&files))
            .collect();
        let names: Vec<_> = calls.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["Edit", "Write", "Delete", "Edit"]);
        assert_eq!(calls[0].1["file_path"], "/work/a.js");
        assert_eq!(calls[0].1["patch"], "@@\n-let a = 1;\n+let a = 2;");
        assert_eq!(calls[1].1["content"], "one\ntwo");
        assert_eq!(calls[3].1["moved_to"], "d.js");
        assert_eq!(sections("no patch"), []);
    }

    #[test]
    fn two_texts_differ_in_hunks_with_their_lines_numbered() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
        let texts = |new| Texts {
            file: "/work/a",
            old: Some(old),
            new,
        };
        let hunks = texts("1\n2\n3\n4\n5\n6\n7\n8\nnine\n10\n").hunks();
        assert_eq!((hunks[0].old_start, hunks[0].new_start), (6, 6));
        assert_eq!(hunks[0].lines, [" 6", " 7", " 8", "-9", "+nine", " 10"]);
        let (name, input) = texts("").as_call(true);
        assert_eq!((name, &input["content"]), ("Delete", &old.into()));
        assert_eq!(texts("").as_call(false).0, "Edit");
    }
}
