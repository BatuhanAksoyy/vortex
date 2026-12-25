//! The "✻ Pondering…" row shown while the agent works: a cycling glyph in
//! the timeline's dot column and a verb that changes per turn.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Global, Hsla, SharedString, TestSupportExt as _, assets::IconName as Lucide,
    component::ActiveTheme as _, div, px, rgb, white,
};

use crate::entry_view::{EntryContext, timeline_row};

pub const FRAME: Duration = Duration::from_millis(120);

/// Grows then shrinks, so the cycle reads as a pulse.
const GLYPHS: &[&str] = &["·", "✢", "✳", "✶", "✻", "✽", "✻", "✶", "✳", "✢"];

const VERBS: &[&str] = &[
    "Pondering",
    "Thinking",
    "Working",
    "Brewing",
    "Mulling",
    "Tinkering",
    "Crafting",
    "Percolating",
    "Simmering",
    "Noodling",
];

/// The brand color of the harness the user works with, set by the window
/// that shows it: Vortex follows Claude's orange, or for Codex the theme's
/// own text color, white in a dark theme, as Codex's monochrome look; the
/// other two have a color each that is no other's.
/// Before a chat picks its harness, Vortex is in its own graphite, as its
/// mark, and no harness's color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Brand {
    #[default]
    Vortex,
    Claude,
    Codex,
    OpenCode,
    Antigravity,
}

impl Global for Brand {}

impl Brand {
    /// Every harness's, with its name as `AgentBackend::name` and the
    /// settings give it.
    pub const HARNESSES: [(Self, &str); 4] = [
        (Self::Claude, "claude"),
        (Self::Codex, "codex"),
        (Self::OpenCode, "opencode"),
        (Self::Antigravity, "antigravity"),
    ];

    /// The brand of harness `name`.
    #[must_use]
    pub fn of(name: &str) -> Self {
        let mut all = Self::HARNESSES.into_iter();
        all.find(|(_, harness)| *harness == name)
            .map_or(Self::Claude, |(brand, _)| brand)
    }

    /// The harness's mark in a list or on a tab.
    #[must_use]
    pub const fn icon(self) -> Lucide {
        match self {
            Self::Vortex | Self::Claude => Lucide::Asterisk,
            Self::Codex => Lucide::Hexagon,
            Self::OpenCode => Lucide::Braces,
            Self::Antigravity => Lucide::Orbit,
        }
    }

    /// The harness's color, or the one the user gave it.
    #[must_use]
    pub fn color(self, cx: &App) -> Hsla {
        self.chosen(cx)
            .map_or_else(|| self.own_color(cx), |color| rgb(color).into())
    }

    #[must_use]
    pub fn own_color(self, cx: &App) -> Hsla {
        match self {
            Self::Claude => rgb(0xd9_77_57).into(),
            Self::Codex | Self::Vortex => cx.theme().foreground,
            Self::OpenCode => rgb(0x8e_4e_c6).into(),
            Self::Antigravity => rgb(0x3e_63_dd).into(),
        }
    }

    fn chosen(self, cx: &App) -> Option<u32> {
        crate::look::ChatLook::current(cx).color(self)
    }

    /// What is drawn on the brand color.
    #[must_use]
    pub fn foreground(self, cx: &App) -> Hsla {
        if self.chosen(cx).is_some() {
            // Dark on a light color, light on a dark one.
            return if self.color(cx).l > 0.6 {
                gpui_kit::black()
            } else {
                white()
            };
        }
        self.own_foreground(cx)
    }

    #[must_use]
    pub fn own_foreground(self, cx: &App) -> Hsla {
        match self {
            Self::Claude | Self::OpenCode | Self::Antigravity => white(),
            Self::Codex | Self::Vortex => cx.theme().background,
        }
    }

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity",
            Self::Vortex => "Vortex",
        }
    }

    fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

/// The brand color, used for the spinner and the send button.
pub fn accent(cx: &App) -> Hsla {
    Brand::current(cx).color(cx)
}

/// The color of an icon or text on [`accent`].
pub fn accent_foreground(cx: &App) -> Hsla {
    Brand::current(cx).foreground(cx)
}

/// What the row says: the turn's verb, or what takes the agent so long.
pub enum Doing {
    Turn(usize),
    Compacting,
    /// Waiting to ask its server again, in these words.
    Retrying(String),
    /// Its subagents work; how many, in words.
    Subagents(String),
    /// Nothing: the user has something to answer first.
    Waiting,
}

impl Doing {
    pub fn subagents(running: usize) -> Option<Self> {
        let said = match running {
            0 => return None,
            1 => "1 subagent running".to_owned(),
            _ => format!("{running} subagents running"),
        };
        Some(Self::Subagents(said))
    }

    /// What the row says, without its ellipsis.
    #[must_use]
    pub fn words(&self) -> &str {
        match self {
            Self::Turn(turn) => VERBS[turn % VERBS.len()],
            Self::Compacting => "Compacting the conversation",
            Self::Retrying(words) | Self::Subagents(words) => words,
            Self::Waiting => "Waiting for your answer",
        }
    }
}

pub fn render(frame: usize, doing: &Doing, context: &EntryContext, cx: &App) -> AnyElement {
    let glyph = match doing {
        Doing::Waiting => "•",
        _ => GLYPHS[frame % GLYPHS.len()],
    };
    let verb = doing.words();
    // The glyph replaces the dot, so the row is drawn with a transparent one.
    timeline_row(gpui_kit::transparent_black(), context, cx)
        .child(
            div()
                .absolute()
                .left(px(-3.))
                .top_0()
                .w(px(14.))
                .text_center()
                .text_color(accent(cx))
                .child(glyph),
        )
        .child(
            div()
                .id("chat-doing")
                .test_support()
                .aria_label(SharedString::from(verb.to_owned()))
                .when(matches!(doing, Doing::Subagents(_)), |this| {
                    let view = context.view.clone();
                    this.cursor_pointer()
                        .hover(Styled::underline)
                        .on_click(move |_, window, cx| {
                            let _ = view.update(cx, |chat, cx| chat.open_agents(None, window, cx));
                        })
                })
                .child(format!("{verb}…")),
        )
        .into_any_element()
}
