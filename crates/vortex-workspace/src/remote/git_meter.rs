//! What the phone is told of the repository: the branch, how far it is from
//! its upstream and the files changed, as a meter in the desktop's words.

use vortex_git::Status;
use vortex_remote::Meter;

/// Files listed one by one; the phone is billed by what each resend holds.
const FILES: usize = 10;

/// The commits are not here: the phone asks for them when it shows them.
pub(super) fn meter(status: &Status) -> Meter {
    let mut notes = vec![match status.changes.len() {
        0 => "No changes".to_owned(),
        1 => "1 changed file".to_owned(),
        many => format!("{many} changed files"),
    }];
    if let Some(upstream) = &status.upstream
        && (status.ahead > 0 || status.behind > 0)
    {
        notes.push(format!("↑{} ↓{} {upstream}", status.ahead, status.behind));
    }
    notes.extend(status.changes.iter().take(FILES).map(|change| {
        format!(
            "{} {}",
            change.kind.letter(),
            vortex_sys::slashed(&change.path)
        )
    }));
    if status.changes.len() > FILES {
        notes.push(format!("and {} more", status.changes.len() - FILES));
    }
    Meter {
        name: "Git".to_owned(),
        value: status
            .branch
            .clone()
            .unwrap_or_else(|| "No branch".to_owned()),
        notes,
        ..Meter::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vortex_git::{Area, Change, Kind};

    use super::*;

    fn change(path: &str, kind: Kind) -> Change {
        Change {
            path: PathBuf::from(path),
            original: None,
            area: Area::Unstaged,
            kind,
        }
    }

    #[test]
    fn a_clean_branch_says_so() {
        let mut status = Status::default();
        status.branch = Some("main".into());
        let meter = meter(&status);
        assert_eq!((meter.name.as_str(), meter.value.as_str()), ("Git", "main"));
        assert_eq!(meter.notes, ["No changes"]);
    }

    #[test]
    fn changes_and_the_distance_from_upstream_are_listed_and_cut() {
        let mut status = Status::default();
        status.upstream = Some("origin/main".into());
        (status.ahead, status.behind) = (2, 1);
        status.changes = (0..12)
            .map(|n| change(&format!("src/f{n}.rs"), Kind::Modified))
            .collect();
        let meter = meter(&status);
        assert_eq!(meter.value, "No branch");
        assert_eq!(meter.notes[0], "12 changed files");
        assert_eq!(meter.notes[1], "↑2 ↓1 origin/main");
        assert_eq!(meter.notes[2], "M src/f0.rs");
        assert_eq!(meter.notes.last().map(String::as_str), Some("and 2 more"));
        assert_eq!(meter.notes.len(), 2 + FILES + 1);
    }
}
