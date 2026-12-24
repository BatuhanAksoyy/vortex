//! What the text boxes do by themselves, as commands with keys to change.

/// What the editor and every text box do by themselves, with the keys they
/// come with; those can be changed like any other command's.
pub struct TextCommand {
    pub id: &'static str,
    pub label: &'static str,
    /// The action's name with gpui-kit, which binds its first keys.
    pub action: &'static str,
}

pub const TEXT_COMMANDS: &[TextCommand] = &[
    text("undo", "Undo", "input::Undo"),
    text("redo", "Redo", "input::Redo"),
    text("actions.find", "Find", "input::Search"),
    text(
        "editor.action.startFindReplaceAction",
        "Replace",
        "input::Replace",
    ),
    text(
        "editor.action.insertCursorAbove",
        "Add Cursor Above",
        "input::AddCursorAbove",
    ),
    text(
        "editor.action.insertCursorBelow",
        "Add Cursor Below",
        "input::AddCursorBelow",
    ),
    text("editor.action.selectAll", "Select All", "input::SelectAll"),
    text("editor.action.indentLines", "Indent Line", "input::Indent"),
    text(
        "editor.action.outdentLines",
        "Outdent Line",
        "input::Outdent",
    ),
    text(
        "cursorWordLeft",
        "Go to Previous Word",
        "input::MoveToPreviousWord",
    ),
    text(
        "cursorWordRight",
        "Go to Next Word",
        "input::MoveToNextWord",
    ),
    text("cursorTop", "Go to Start", "input::MoveToStart"),
    text("cursorBottom", "Go to End", "input::MoveToEnd"),
    text(
        "deleteWordLeft",
        "Delete Word Before",
        "input::DeleteToPreviousWordStart",
    ),
    text(
        "deleteWordRight",
        "Delete Word After",
        "input::DeleteToNextWordEnd",
    ),
];

const fn text(id: &'static str, label: &'static str, action: &'static str) -> TextCommand {
    TextCommand { id, label, action }
}

#[cfg(test)]
mod tests {
    #[gpui_kit::test]
    fn every_text_command_is_an_action_of_the_text_boxes(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            for command in super::TEXT_COMMANDS {
                assert!(
                    cx.build_action(command.action, None).is_ok(),
                    "{}",
                    command.action
                );
            }
        });
    }
}
