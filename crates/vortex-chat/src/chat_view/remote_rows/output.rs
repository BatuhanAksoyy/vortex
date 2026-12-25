//! An output cut to what a phone is sent of it.

/// Lines shown of the start of an output whose end matters more.
const FIRST_LINES: usize = 4;

/// The first `most` characters of `output`, whole lines where it can, and
/// whether there was more.
pub(super) fn start(output: &str, most: usize) -> (String, bool) {
    let Some((end, _)) = output.char_indices().nth(most) else {
        return (output.to_owned(), false);
    };
    let line = output[..end].rfind('\n').filter(|line| *line > end / 2);
    let shown = &output[..line.unwrap_or(end)];
    let left = output[shown.len()..].trim_matches('\n').lines().count();
    (format!("{shown}\n… {}", lines_words(left, "more")), true)
}

/// The first lines of `output` and its end, up to `most` characters: a
/// command says at its end what came of it.
pub(super) fn around(output: &str, most: usize) -> (String, bool) {
    if output.chars().count() <= most {
        return (output.to_owned(), false);
    }
    let lines: Vec<&str> = output.lines().collect();
    let first: Vec<&str> = lines.iter().copied().take(FIRST_LINES).collect();
    let mut left = most.saturating_sub(first.iter().map(|line| line.chars().count() + 1).sum());
    let mut from = lines.len();
    while from > first.len() {
        let length = lines[from - 1].chars().count() + 1;
        if length > left {
            break;
        }
        left -= length;
        from -= 1;
    }
    let skipped = from.saturating_sub(first.len());
    if skipped == 0 || from == lines.len() {
        // A line too long to show either end of.
        return start(output, most);
    }
    let head = first.join("\n");
    let tail = lines[from..].join("\n");
    let left_out = lines_words(skipped, "left out");
    (format!("{head}\n… {left_out} …\n{tail}"), true)
}

fn lines_words(count: usize, rest: &str) -> String {
    let noun = if count == 1 { "line" } else { "lines" };
    format!("{count} {noun} {rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_keeps_its_end_and_says_how_much_is_left_out() {
        let output: Vec<String> = (1..=160).map(|n| format!("test {n} ok")).collect();
        let output = output.join("\n") + "\nerror: test 161 failed";
        let (shown, cut) = around(&output, 200);
        assert!(cut);
        assert!(shown.starts_with("test 1 ok\ntest 2 ok\n"), "{shown}");
        assert!(shown.ends_with("error: test 161 failed"), "{shown}");
        assert!(shown.contains(" lines left out …\n"), "{shown}");
        assert_eq!(around("short", 200), ("short".to_owned(), false));
    }

    #[test]
    fn what_is_read_shows_from_its_start() {
        let output = "a line of a file\n".repeat(40);
        let (shown, cut) = start(&output, 100);
        assert!(cut);
        assert!(shown.ends_with("\n… 35 lines more"), "{shown}");
        let one = "x".repeat(300);
        assert_eq!(
            around(&one, 100).0.chars().filter(|c| *c == 'x').count(),
            100
        );
    }
}
