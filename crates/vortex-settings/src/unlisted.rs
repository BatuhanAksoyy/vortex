//! The settings the settings page has no control for, which are changed in
//! the file, in a dialog of their own or by an agent.

/// Each key with what it is.
pub const UNLISTED: [(&str, &str); 16] = [
    (
        "chat.toolbar.top",
        "What the session's title bar holds at its end, in order",
    ),
    (
        "chat.toolbar.bottom_start",
        "What the strip under the message box holds at its start",
    ),
    (
        "chat.toolbar.bottom_end",
        "What the strip under the message box holds at its end",
    ),
    (
        "files.exclude",
        "Names left out of the file tree and \"Go to file\"",
    ),
    (
        "layout.activity_order",
        "The order of the activity bar's pages",
    ),
    (
        "git.commit.strip",
        "Patterns whose lines are taken out of commit messages",
    ),
    (
        "git.commit.subject_max",
        "The most characters of a commit's first line; 0 for no limit",
    ),
    (
        "git.commit.conventional",
        "Whether the first line must read `type(scope): subject`",
    ),
    (
        "git.commit.instructions",
        "What whoever writes a commit message is told, a line each",
    ),
    (
        "git.commit.require",
        "Patterns a commit message must match, each of them",
    ),
    (
        "git.commit.forbid",
        "Patterns a commit message must not match",
    ),
    (
        "git.commit.trigger",
        "When an agent's work is committed: \"agent\" or \"task_done\"",
    ),
    (
        "git.commit.writer.agent",
        "The agent that writes commit messages",
    ),
    (
        "git.commit.writer.model",
        "The model that writes commit messages",
    ),
    (
        "git.push.protected",
        "Branches pushed to only once the user confirms",
    ),
    (
        "git.push.remote",
        "Where a branch that tracks none is pushed to",
    ),
];

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::UNLISTED;

    fn leaves(at: &str, value: &Value, into: &mut Vec<String>) {
        let Value::Object(fields) = value else {
            into.push(at.to_owned());
            return;
        };
        for (name, value) in fields {
            let at = if at.is_empty() {
                name.clone()
            } else {
                format!("{at}.{name}")
            };
            leaves(&at, value, into);
        }
    }

    #[test]
    fn every_setting_is_on_the_page_or_listed_here() {
        let defaults = crate::load::parse_jsonc(crate::DEFAULT_SETTINGS).unwrap();
        let mut keys = Vec::new();
        leaves("", &defaults, &mut keys);
        for key in &keys {
            let page = crate::find(key).is_some();
            let here = UNLISTED.iter().any(|(unlisted, _)| unlisted == key);
            assert!(page != here, "{key}: on the page {page}, listed {here}");
        }
        for (key, _) in UNLISTED {
            assert!(keys.iter().any(|it| it == key), "{key} is no setting");
        }
    }
}
