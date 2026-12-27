//! The `/` commands as a paired phone meets them: the list its menu offers,
//! and what becomes of the ones Vortex answers itself when the phone sends
//! one. Those that open a desktop panel are no use on a phone, which opens
//! its own sheet for them; an older phone that sends one is told where it is.

use gpui_kit::{Context, Window};
use vortex_agent::SlashCommand;

use super::ChatView;
use crate::slash::NativeCommand;

/// How much of a command's description and hint the phone is sent: its
/// menu shows one line of each, and every message the relay carries is billed.
const MAX_WORDS: usize = 120;

/// How much text the list carries at most, well under the relay's frame
/// limit (256 KiB), which would close Vortex's connection: an agent with many
/// plugins and skills offers hundreds of commands.
const MAX_LIST: usize = 64 * 1024;

impl ChatView {
    /// The commands the agent offers, as the phone's menu lists them.
    #[must_use]
    pub fn remote_commands(&self) -> Vec<SlashCommand> {
        within_list(self.agent.commands().iter().map(|command| SlashCommand {
            description: cut(&command.description),
            argument_hint: cut(&command.argument_hint),
            ..command.clone()
        }))
    }

    /// Runs a command Vortex answers itself, sent from the phone.
    pub(super) fn remote_native(
        &mut self,
        command: NativeCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match command {
            NativeCommand::Clear => {
                self.new_conversation(window, cx);
                Ok(())
            }
            NativeCommand::Model(Some(name)) => {
                let id = self
                    .agent
                    .models()
                    .iter()
                    .find(|model| {
                        model.id.eq_ignore_ascii_case(&name)
                            || model.name.eq_ignore_ascii_case(&name)
                    })
                    .map(|model| model.id.clone())
                    .ok_or("That model is not one this session offers.")?;
                self.set_model(&id, cx);
                Ok(())
            }
            NativeCommand::Model(None) => {
                Err("Choose the model from the chips above the message box.".to_owned())
            }
            NativeCommand::Login => Err("Sign in on your computer, in Vortex.".to_owned()),
            NativeCommand::Usage => {
                Err("The usage is the chip at the top of the session.".to_owned())
            }
            NativeCommand::Context => {
                Err("The context is the chip above the message box.".to_owned())
            }
            NativeCommand::Hooks => {
                Err("The hooks are shown in Vortex on the computer.".to_owned())
            }
        }
    }
}

/// The first of `commands` whose text fits in `MAX_LIST`.
fn within_list(commands: impl Iterator<Item = SlashCommand>) -> Vec<SlashCommand> {
    let mut left = MAX_LIST;
    commands
        .map_while(|command| {
            let size = command.name.len()
                + command.description.len()
                + command.argument_hint.len()
                + command.aliases.iter().map(String::len).sum::<usize>();
            left = left.checked_sub(size)?;
            Some(command)
        })
        .collect()
}

/// `text` cut to `MAX_WORDS` characters, on a character boundary.
fn cut(text: &str) -> String {
    match text.char_indices().nth(MAX_WORDS) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_description_is_cut_on_a_character() {
        let long = "ç".repeat(MAX_WORDS + 5);
        let cut = cut(&long);
        assert_eq!(cut.chars().count(), MAX_WORDS + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(super::cut("short"), "short");
    }

    #[test]
    fn the_list_stops_before_it_outgrows_a_frame() {
        let command = |index: usize| SlashCommand {
            name: format!("command-{index}"),
            description: "d".repeat(MAX_WORDS),
            argument_hint: "h".repeat(MAX_WORDS),
            aliases: Vec::new(),
        };
        let kept = within_list((0..10_000).map(command));
        assert!(!kept.is_empty() && kept.len() < 10_000);
        let text: usize = kept
            .iter()
            .map(|one| one.name.len() + one.description.len() + one.argument_hint.len())
            .sum();
        assert!(text <= MAX_LIST);
        assert_eq!(within_list((0..3).map(command)).len(), 3);
    }
}
