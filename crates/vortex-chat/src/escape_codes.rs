//! The codes a program colors its output with, which a terminal draws and a
//! chat would show as they are written.

use std::borrow::Cow;

const ESCAPE: char = '\u{1b}';
const BELL: char = '\u{7}';

/// `text` without the codes in it.
pub fn without(text: &str) -> Cow<'_, str> {
    let mut parts = text.split(ESCAPE);
    let first = parts.next().unwrap_or_default();
    if first.len() == text.len() {
        return text.into();
    }
    let mut plain = first.to_owned();
    for part in parts {
        plain.push_str(after_code(part));
    }
    plain.into()
}

/// What follows the code that `text`, which came after an escape, begins with.
fn after_code(text: &str) -> &str {
    let mut chars = text.chars();
    match chars.next() {
        // Colors and the cursor: numbers, then a character that ends it.
        Some('[') => {
            let rest = chars.as_str();
            let end = rest.find(|c: char| ('@'..='~').contains(&c));
            end.map_or("", |end| &rest[end + 1..])
        }
        // Titles and links go on to a bell, or to an escape of their own.
        Some(']') => chars.as_str().split_once(BELL).map_or("", |(_, rest)| rest),
        Some(_) => chars.as_str(),
        None => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_titles_and_links_are_left_out() {
        assert_eq!(
            without("\u{1b}[31mred\u{1b}[0m \u{1b}[1;38;5;9mbold\u{1b}[m\n"),
            "red bold\n"
        );
        assert_eq!(without("\u{1b}]0;title\u{7}a\u{1b}[2Kb"), "ab");
        assert_eq!(
            without("\u{1b}]8;;https://a.b\u{1b}\\here\u{1b}]8;;\u{1b}\\ now"),
            "here now"
        );
        assert_eq!(without("cut \u{1b}[3"), "cut ");
    }

    #[test]
    fn plain_text_stays_as_it_is() {
        assert!(matches!(without("a[31m ş\n"), Cow::Borrowed(_)));
    }
}
