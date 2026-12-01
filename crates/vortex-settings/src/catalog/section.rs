//! The groups the settings page lists its settings in.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Editor,
    Files,
    Layout,
    Chat,
    Git,
    Updates,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Editor,
        Self::Files,
        Self::Layout,
        Self::Chat,
        Self::Git,
        Self::Updates,
    ];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Editor => "Editor",
            Self::Files => "Files",
            Self::Layout => "Layout",
            Self::Chat => "Chat",
            Self::Git => "Git",
            Self::Updates => "Updates",
        }
    }
}
