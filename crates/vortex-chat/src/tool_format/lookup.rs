//! Calls that only look something up, folded into one line.

use std::fmt::Write as _;

use super::plural;
use crate::browser_step;

/// What a call that only looks something up in the project does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Read,
    Search,
    /// A step in the browser.
    Page,
}

impl Lookup {
    pub fn of(tool: &str) -> Option<Self> {
        match tool {
            "Read" => Some(Self::Read),
            "Grep" | "Glob" | "LS" => Some(Self::Search),
            _ => browser_step::browser_tool(tool).map(|_| Self::Page),
        }
    }

    /// `all` in words: `Read 3 files, made 2 searches`.
    pub fn said(all: &[Self]) -> String {
        let count = |kind| all.iter().filter(|it| **it == kind).count();
        let read = match count(Self::Read) {
            0 => None,
            files => Some(format!("Read {}", plural(files, "file"))),
        };
        let searched = match count(Self::Search) {
            0 => None,
            times if read.is_some() => Some(format!("made {}", searches(times))),
            times => Some(format!("Made {}", searches(times))),
        };
        let looked = [read, searched].into_iter().flatten();
        let mut said = looked.collect::<Vec<_>>().join(", ");
        let steps = count(Self::Page);
        if steps > 0 {
            let used = if said.is_empty() { "Used" } else { ", used" };
            let _ = write!(said, "{used} the browser, {}", plural(steps, "step"));
        }
        said
    }
}

fn searches(count: usize) -> String {
    if count == 1 {
        "1 search".to_owned()
    } else {
        format!("{count} searches")
    }
}
