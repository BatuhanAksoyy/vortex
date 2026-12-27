//! What the skills panel says about a skill.

use vortex_agent::{SkillLock, SkillState};

/// A plugin's skill is listed as `plugin:skill`.
pub(super) fn from_plugin(name: &str) -> String {
    match name.split_once(':') {
        Some((plugin, _)) => format!(
            "Part of the plugin {plugin}. To turn it off, run claude plugin disable {plugin} in \
             a terminal and start a new session."
        ),
        None => "Part of a plugin. To turn it off, disable the plugin with claude plugin disable \
                 in a terminal and start a new session."
            .to_owned(),
    }
}

/// `project` reads `Project`.
pub(super) fn source_label(source: &str) -> String {
    let mut chars = source.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

pub(super) fn state_label(state: SkillState) -> &'static str {
    match state {
        SkillState::On => "On",
        SkillState::NameOnly => "Name only",
        SkillState::UserOnly => "User only",
        SkillState::Off => "Off",
    }
}

pub(super) fn state_meaning(state: SkillState) -> &'static str {
    match state {
        SkillState::On => "The agent sees it, and you can run it",
        SkillState::NameOnly => "The agent sees its name only, not its description",
        SkillState::UserOnly => "You can run it; the agent does not see it",
        SkillState::Off => "Hidden from the agent and from the command list",
    }
}

pub(super) fn lock_reason(lock: SkillLock) -> &'static str {
    match lock {
        SkillLock::Plugin => "Managed with its plugin",
        SkillLock::Author => "Set in the skill's own file",
        SkillLock::Policy => "Set by a higher-priority configuration",
        SkillLock::ReservedName => {
            "Settings can't store an entry with this name; rename the skill's folder or file to \
             configure it"
        }
    }
}
