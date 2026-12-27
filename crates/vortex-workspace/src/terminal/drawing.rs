//! Text that draws rather than says.

/// Whether `text` only draws, as progress bars and prompts' arrows do:
/// their pieces are to match the cells beside them.
pub(super) fn is_drawing(text: &str) -> bool {
    let drawing = |c: char| matches!(c, '\u{2500}'..='\u{259f}' | '\u{e0a0}'..='\u{e0d7}');
    text.chars().all(|c| c == ' ' || drawing(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_and_arrows_only_draw() {
        assert!(is_drawing("██▌  "));
        assert!(!is_drawing("█ 40%"));
    }
}
