use super::*;
use LineChange::{
    CopyDown, CopyUp, Delete, InsertAbove, InsertBelow, MoveDown, MoveUp, ToggleComment,
};

/// `marked` with `[` and `]` around what is selected, or `|` where the
/// cursor is, changed and written the same way.
fn changed(marked: &str, change: LineChange) -> Option<String> {
    let (text, selected) = read(marked);
    let edit = change_lines(&text, &selected, change)?;
    Some(written(&text, &edit))
}

fn read(marked: &str) -> (String, Range<usize>) {
    if let Some(at) = marked.find('|') {
        return (marked.replace('|', ""), at..at);
    }
    let start = marked.find('[').unwrap();
    let end = marked.rfind(']').unwrap() - 1;
    let text = marked.replacen('[', "", 1);
    let last = text.rfind(']').unwrap();
    (
        format!("{}{}", &text[..last], &text[last + 1..]),
        start..end,
    )
}

fn written(text: &str, edit: &Edit) -> String {
    let mut text = text.to_owned();
    text.replace_range(edit.range.clone(), &edit.text);
    if edit.selected.is_empty() {
        text.insert(edit.selected.start, '|');
    } else {
        text.insert(edit.selected.end, ']');
        text.insert(edit.selected.start, '[');
    }
    text
}

#[test]
fn lines_move_past_each_other() {
    let up = changed("one\ntw|o\nthree", MoveUp);
    assert_eq!(up.as_deref(), Some("tw|o\none\nthree"));
    let down = changed("one\ntw|o\nthree", MoveDown);
    assert_eq!(down.as_deref(), Some("one\nthree\ntw|o"));
    let both = changed("one\n[two\nthr]ee\nfour\n", MoveUp);
    assert_eq!(both.as_deref(), Some("[two\nthr]ee\none\nfour\n"));
    // Selected with the end of the line, as Select Line leaves it.
    let whole = changed("one\n[two\n]three\n", MoveDown);
    assert_eq!(whole.as_deref(), Some("one\nthree\n[two]\n"));
    assert_eq!(changed("on|e\ntwo", MoveUp), None);
    assert_eq!(changed("one\ntw|o", MoveDown), None);
    let ends = changed("one\r\ntw|o\r\n", MoveUp);
    assert_eq!(ends.as_deref(), Some("tw|o\r\none\r\n"));
}

#[test]
fn lines_are_copied_deleted_and_added() {
    let copy = |marked, change| changed(marked, change).unwrap();
    assert_eq!(copy("a\nb|c", CopyDown), "a\nbc\nb|c");
    assert_eq!(copy("a\nb|c", CopyUp), "a\nb|c\nbc");
    assert_eq!(copy("a\n[b\nc]\nd", CopyDown), "a\nb\nc\n[b\nc]\nd");
    assert_eq!(copy("a\nb|c\nd", Delete), "a\n|d");
    assert_eq!(copy("a\nb|c", Delete), "a|");
    assert_eq!(copy("b|c", Delete), "|");
    assert_eq!(copy("  a|b\nc", InsertBelow), "  ab\n  |\nc");
    assert_eq!(copy("  a|b\nc", InsertAbove), "  |\n  ab\nc");
    assert_eq!(copy("a|b\r\nc", InsertBelow), "ab\r\n|\r\nc");
}

#[test]
fn lines_become_comments_and_back() {
    let slashes = ToggleComment(CommentMarks {
        before: "//",
        after: "",
    });
    let toggled = |marked: &str, change| changed(marked, change).unwrap();
    assert_eq!(toggled("  a|b", slashes), "  // a|b");
    assert_eq!(toggled("  // a|b", slashes), "  a|b");
    assert_eq!(toggled("|ab", slashes), "// |ab");
    let block = "[fn a() {\n    b\n\n}]\n";
    let commented = "[// fn a() {\n//     b\n\n// }]\n";
    assert_eq!(toggled(block, slashes), commented);
    assert_eq!(toggled(commented, slashes), block);
    let html = ToggleComment(CommentMarks {
        before: "<!--",
        after: "-->",
    });
    assert_eq!(
        toggled("[<b>\r\n</b>]", html),
        "[<!-- <b> -->\r\n<!-- </b> -->]"
    );
    assert_eq!(toggled("[<!-- <b> -->]", html), "[<b>]");
    assert_eq!(changed("|", slashes), None, "nothing to comment");
}

#[test]
fn home_goes_to_the_first_letter_and_then_to_the_start() {
    let text = "a\n    let x;\n";
    assert_eq!(line_home(text, 12), 6);
    assert_eq!(line_home(text, 6), 2);
    assert_eq!(line_home(text, 2), 6);
    assert_eq!(line_home("ab", 1), 0);
}

#[test]
fn a_selection_is_put_in_what_was_typed() {
    let typed = |typed| surround("say hi now", &(4..6), typed).map(|edit| edit.text);
    assert_eq!(typed("(").as_deref(), Some("(hi)"));
    assert_eq!(typed("\"").as_deref(), Some("\"hi\""));
    assert_eq!(typed("a"), None);
    assert_eq!(surround("say", &(1..1), "("), None);
}

#[test]
fn words_and_their_like_are_found() {
    let text = "send(to_all); send(to_one)";
    assert_eq!(word_at(text, 2), Some(0..4));
    assert_eq!(word_at(text, 4), Some(0..4), "at its end");
    assert_eq!(word_at(text, 12), None, "between two others");
    assert_eq!(next_same(text, &(0..4)), Some(14..18));
    assert_eq!(next_same(text, &(14..18)), Some(0..4), "round again");
    assert_eq!(next_same(text, &(5..11)), None, "the only one");
}

#[test]
fn whole_lines_are_taken_with_their_ends() {
    assert_eq!(whole_lines("a\nbc\nd", &(3..3)), 2..5);
    assert_eq!(whole_lines("a\nbc", &(3..3)), 2..4);
    assert_eq!(whole_lines("a\r\nb", &(0..0)), 0..3);
}
