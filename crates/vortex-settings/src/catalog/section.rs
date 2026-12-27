//! The groups the settings page lists its settings in.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Editor,
    Files,
    Terminal,
    Layout,
    Chat,
    Git,
    Remote,
    Updates,
}

impl Section {
    pub const ALL: [Self; 9] = [
        Self::Appearance,
        Self::Editor,
        Self::Files,
        Self::Terminal,
        Self::Layout,
        Self::Chat,
        Self::Git,
        Self::Remote,
        Self::Updates,
    ];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Editor => "Editor",
            Self::Files => "Files",
            Self::Terminal => "Terminal",
            Self::Layout => "Layout",
            Self::Chat => "Sessions",
            Self::Git => "Git",
            Self::Remote => "Remote",
            Self::Updates => "Updates",
        }
    }
}
