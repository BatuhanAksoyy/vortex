//! Throwing changes away: a file's whole change goes back to what is
//! staged or committed, a new file goes to the trash. Asked first, as git
//! keeps no copy.

use std::path::Path;

use gpui_kit::{Context, Window};
use vortex_chat::alert::{self, Choice};
use vortex_git::{Area, Change};

use super::{GitPage, committing::Done, unread::listed};

/// Whether `area` holds changes that can be thrown away; the others are
/// unstaged or resolved first.
pub(super) const fn can_discard(area: Area) -> bool {
    matches!(area, Area::Unstaged | Area::Untracked)
}

impl GitPage {
    pub(super) fn ask_discard(changes: Vec<Change>, window: &mut Window, cx: &mut Context<Self>) {
        let (title, description, label) = words(&changes);
        let view = cx.entity().downgrade();
        let discard = Choice::new("ok", label, move |window, cx| {
            let changes = changes.clone();
            let _ = view.update(cx, |this, cx| this.discard(changes, window, cx));
        });
        let choices = vec![Choice::cancel("cancel"), discard.main().danger()];
        alert::ask(title, description, choices, window, cx);
    }

    fn discard(&mut self, changes: Vec<Change>, window: &mut Window, cx: &mut Context<Self>) {
        self.write(window, cx, Done::Staging, move |root| {
            let is_new = |change: &Change| change.area == Area::Untracked;
            let (new, known): (Vec<_>, Vec<_>) = changes.into_iter().partition(is_new);
            for change in new {
                vortex_project::trash(&root.join(change.path))?;
            }
            if known.is_empty() {
                Ok(())
            } else {
                vortex_git::discard(root, &known)
            }
        });
    }
}

/// The question, what it means, and the button that says yes.
fn words(changes: &[Change]) -> (String, String, &'static str) {
    let new = changes.iter().filter(|it| it.area == Area::Untracked);
    let new = new.count();
    let known = changes.len() - new;
    let back = "go back to how they are staged, or committed.";
    match changes {
        [one] => {
            let name = vortex_sys::slashed(&one.path);
            if new == 1 {
                let title = format!("Move {name} to the trash?");
                let said = "It is a new file, so git has no copy of it.";
                (title, said.to_owned(), "Move to Trash")
            } else {
                let title = format!("Discard the changes in {name}?");
                let said = "The file goes back to how it is staged, or committed. This cannot \
                            be undone.";
                (title, said.to_owned(), "Discard")
            }
        }
        _ if known == 0 => (
            format!("Move {new} new files to the trash?"),
            "Git has no copy of them.".to_owned(),
            "Move to Trash",
        ),
        _ => (
            format!("Discard the changes in {} files?", changes.len()),
            format!("They {back} This cannot be undone."),
            "Discard",
        ),
    }
}

impl GitPage {
    /// Asks before files that may hold secrets are staged; `None` when
    /// none of `changes` is new and named like one.
    pub(super) fn ask_secrets(
        changes: &[Change],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<()> {
        let is_secret = |change: &Change| {
            change.area == Area::Untracked && vortex_git::holds_secrets(&change.path)
        };
        let (secret, rest): (Vec<Change>, Vec<Change>) =
            changes.iter().cloned().partition(is_secret);
        if secret.is_empty() {
            return None;
        }
        let names: Vec<String> = secret
            .iter()
            .map(|change| vortex_sys::slashed(&change.path))
            .collect();
        let title = format!("Stage {}?", listed(&names));
        let said = "By the name, this may hold passwords or keys. Once committed and pushed, \
                    anyone with the repository can read them.";
        let all = changes.to_vec();
        let (one, other) = (cx.entity().downgrade(), cx.entity().downgrade());
        let ignore = Choice::new("ignore", "Add to .gitignore", move |window, cx| {
            // From the top, so that only this file is meant.
            let names: Vec<String> = names.iter().map(|name| format!("/{name}")).collect();
            let rest = rest.clone();
            let leave_out = move |root: &Path| {
                vortex_git::ignore(root, &names)?;
                match rest.as_slice() {
                    [] => Ok(()),
                    rest => vortex_git::stage(root, rest),
                }
            };
            let _ = one.update(cx, |this, cx| {
                this.write(window, cx, Done::Staging, leave_out);
            });
        });
        let stage = Choice::new("stage", "Stage Anyway", move |window, cx| {
            let all = all.clone();
            let _ = other.update(cx, |this, cx| this.stage_now(all, window, cx));
        });
        let choices = vec![Choice::cancel("cancel"), stage, ignore.main()];
        alert::ask(title, said, choices, window, cx);
        Some(())
    }
}
