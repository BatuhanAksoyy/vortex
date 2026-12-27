//! The `@` of a message as data: the path being typed after one, and the
//! message once a file is picked. Kept free of GPUI so the rules are
//! unit-tested directly.

use std::ops::Range;

/// The path being typed after an `@`, up to the cursor, and where the word
/// with its `@` stands in `text`. An `@` inside a word, as in an address,
/// is no mention.
pub fn typed(text: &str, cursor: usize) -> Option<(Range<usize>, &str)> {
    let before = text.get(..cursor)?;
    let start = before.rfind(char::is_whitespace).map_or(0, |at| {
        at + before[at..].chars().next().map_or(1, char::len_utf8)
    });
    let path = before[start..].strip_prefix('@')?;
    let rest = &text[cursor..];
    let end = cursor + rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some((start..end, path))
}

/// `text` with the word at `word` naming `path`, and where the cursor goes:
/// on to the next word after a file, and right after a folder, which can be
/// narrowed down further.
pub fn complete(text: &str, word: &Range<usize>, path: &str) -> (String, usize) {
    let folder = path.ends_with('/');
    let named = if path.contains(char::is_whitespace) {
        format!("@\"{path}\"")
    } else {
        format!("@{path}")
    };
    let rest = &text[word.end..];
    let space = if folder || rest.starts_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    let head = format!("{}{named}{space}", &text[..word.start]);
    let past_space = usize::from(!folder && space.is_empty());
    let cursor = head.len() + past_space;
    (head + rest, cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_at_sign_starts_a_path_only_at_the_start_of_a_word() {
        assert_eq!(typed("@", 1), Some((0..1, "")));
        assert_eq!(typed("see @src/ma now", 11), Some((4..11, "src/ma")));
        assert_eq!(typed("see\n@a", 6), Some((4..6, "a")));
        assert_eq!(typed("see @src now", 6), Some((4..8, "s")));
        assert_eq!(typed("me@example.com", 14), None);
        assert_eq!(typed("see @src now", 12), None);
        assert_eq!(typed("no", 2), None);
    }

    #[test]
    fn a_picked_path_takes_the_place_of_what_was_typed() {
        let (text, cursor) = complete("fix @ma", &(4..7), "src/main.rs");
        assert_eq!((text.as_str(), cursor), ("fix @src/main.rs ", 17));
        let (text, cursor) = complete("fix @ma now", &(4..7), "src/main.rs");
        assert_eq!(
            (text.as_str(), &text[cursor..]),
            ("fix @src/main.rs now", "now")
        );
        let (text, cursor) = complete("@s", &(0..2), "src/");
        assert_eq!((text.as_str(), cursor), ("@src/", 5));
        let (text, _) = complete("@m", &(0..2), "my file.rs");
        assert_eq!(text, "@\"my file.rs\" ");
    }
}
