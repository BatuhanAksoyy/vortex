//! What the chats take from the settings.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ChatSettings {
    pub sleep_after_minutes: u64,
    /// Off, Enter breaks the line and the platform's Ctrl or Cmd with it
    /// sends.
    pub enter_sends: bool,
    pub notify_waiting: Notify,
    pub notify_finished: Notify,
    pub longest_paste_lines: usize,
    pub full_width: bool,
    pub group_lookups: bool,
    pub toolbar: ChatToolbar,
    pub usage_meter: UsageMeter,
    pub colors: HarnessColors,
}

/// When the system shows a notification of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notify {
    Never,
    /// While the chat is not in front of the user.
    InBackground,
    Always,
}

/// The items of each place, by name; unknown names are left out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChatToolbar {
    pub top: Vec<String>,
    pub bottom_start: Vec<String>,
    pub bottom_end: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageMeter {
    Fuller,
    Session,
    Weekly,
    Both,
}

/// `#rrggbb`, or empty for the harness's own color.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HarnessColors {
    pub claude: String,
    pub codex: String,
    pub opencode: String,
    pub antigravity: String,
}

impl HarnessColors {
    /// The one of harness `name`.
    #[must_use]
    pub fn of(&self, name: &str) -> Option<&str> {
        Some(match name {
            "claude" => &self.claude,
            "codex" => &self.codex,
            "opencode" => &self.opencode,
            "antigravity" => &self.antigravity,
            _ => return None,
        })
    }
}

/// `color` as `0xrrggbb`, when it is a `#rrggbb` color.
#[must_use]
pub fn parse_color(color: &str) -> Option<u32> {
    let hex = color.strip_prefix('#').filter(|hex| hex.len() == 6)?;
    u32::from_str_radix(hex, 16).ok()
}

impl ChatSettings {
    /// How long a chat may stay idle; `None` keeps it running.
    #[must_use]
    pub fn sleep_after(&self) -> Option<std::time::Duration> {
        (self.sleep_after_minutes > 0)
            .then(|| std::time::Duration::from_mins(self.sleep_after_minutes))
    }

    /// Lines a paste may have and still go in the box; `None` for any.
    #[must_use]
    pub fn longest_paste(&self) -> Option<usize> {
        (self.longest_paste_lines > 0).then_some(self.longest_paste_lines)
    }
}
