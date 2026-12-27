//! How every chat is laid out: which buttons and meters sit in the title
//! bar and which on the composer's strip, in what order, how the usage
//! meter reads and each harness's color. The window sets it from the
//! settings; the chat's panel for it changes it and reports the change.

use std::collections::BTreeMap;

use gpui_kit::{App, Global};

use crate::Brand;

/// The colors offered for a harness, beside its own.
pub const HARNESS_COLORS: [(u32, &str); 8] = [
    (0xe5_48_4d, "Red"),
    (0xf7_6b_15, "Orange"),
    (0xff_b2_24, "Amber"),
    (0x30_a4_6c, "Green"),
    (0x12_a5_94, "Teal"),
    (0x3e_63_dd, "Blue"),
    (0x8e_4e_c6, "Violet"),
    (0xd6_40_9f, "Pink"),
];

/// A button or meter that can be moved or hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Processes,
    Account,
    Usage,
    NewChat,
    Attach,
    Skills,
    Hooks,
    Mcp,
    Mode,
    Model,
    Effort,
    Agents,
    Tokens,
    Cache,
    Context,
}

impl Item {
    pub const ALL: [Self; 15] = [
        Self::Processes,
        Self::Account,
        Self::Usage,
        Self::NewChat,
        Self::Attach,
        Self::Skills,
        Self::Hooks,
        Self::Mcp,
        Self::Mode,
        Self::Model,
        Self::Effort,
        Self::Agents,
        Self::Tokens,
        Self::Cache,
        Self::Context,
    ];

    /// Its name in the settings.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.names().0
    }

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.name() == name)
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        self.names().1
    }

    /// What the agent may do without asking is never out of sight.
    #[must_use]
    pub const fn is_always_shown(self) -> bool {
        matches!(self, Self::Mode)
    }

    /// The bar it is in unless moved.
    #[must_use]
    pub fn usual_spot(self) -> Spot {
        let place = ChatLook::default().place(self);
        place.map_or(Spot::Top, |(spot, _)| spot)
    }

    /// Its name in the settings and the one shown.
    fn names(self) -> (&'static str, &'static str) {
        NAMES
            .iter()
            .find(|(item, ..)| *item == self)
            .map_or(("", ""), |(_, name, label)| (*name, *label))
    }
}

const NAMES: [(Item, &str, &str); 15] = [
    (Item::Processes, "processes", "Processes"),
    (Item::Account, "account", "Account"),
    (Item::Usage, "usage", "Usage"),
    (Item::NewChat, "new_chat", "New Conversation"),
    (Item::Attach, "attach", "Attach"),
    (Item::Skills, "skills", "Skills"),
    (Item::Hooks, "hooks", "Hooks"),
    (Item::Mcp, "mcp", "MCP Servers"),
    (Item::Mode, "mode", "Mode"),
    (Item::Model, "model", "Model"),
    (Item::Effort, "effort", "Effort"),
    (Item::Agents, "agents", "Agents"),
    (Item::Tokens, "tokens", "Tokens"),
    (Item::Cache, "cache", "Prompt Cache"),
    (Item::Context, "context", "Context"),
];

/// Where items sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The title bar, after the conversation's name.
    Top,
    /// The composer's strip, from its left.
    BottomStart,
    /// The composer's strip, before the send button.
    BottomEnd,
}

impl Spot {
    pub const ALL: [Self; 3] = [Self::Top, Self::BottomStart, Self::BottomEnd];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Top => "Top row",
            Self::BottomStart => "Composer, left",
            Self::BottomEnd => "Composer, right",
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::BottomStart => "bottom_start",
            Self::BottomEnd => "bottom_end",
        }
    }
}

/// What the usage meter reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsageShown {
    /// The window nearer its limit.
    #[default]
    Fuller,
    Session,
    Weekly,
    Both,
}

impl UsageShown {
    pub const ALL: [Self; 4] = [Self::Fuller, Self::Session, Self::Weekly, Self::Both];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fuller => "fuller",
            Self::Session => "session",
            Self::Weekly => "weekly",
            Self::Both => "both",
        }
    }

    #[must_use]
    pub fn named(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|shown| shown.name() == name)
            .unwrap_or_default()
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fuller => "Nearest limit",
            Self::Session => "5-hour limit",
            Self::Weekly => "Weekly limit",
            Self::Both => "Both",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLook {
    pub top: Vec<Item>,
    pub bottom_start: Vec<Item>,
    pub bottom_end: Vec<Item>,
    pub usage: UsageShown,
    /// The color the user gave a harness, as `0xrrggbb`.
    pub colors: BTreeMap<Brand, u32>,
}

impl Default for ChatLook {
    fn default() -> Self {
        use Item::{
            Account, Agents, Attach, Cache, Context, Effort, Hooks, Mcp, Mode, Model, NewChat,
            Processes, Skills, Tokens, Usage,
        };
        Self {
            top: vec![Processes, Account, Usage, NewChat],
            bottom_start: vec![Attach, Skills, Hooks, Mcp, Mode, Model, Effort],
            bottom_end: vec![Agents, Tokens, Cache, Context],
            usage: UsageShown::Fuller,
            colors: BTreeMap::new(),
        }
    }
}

impl Global for ChatLook {}

impl ChatLook {
    /// The look the window set, or the default one.
    #[must_use]
    pub fn current(cx: &App) -> &Self {
        static DEFAULT: std::sync::LazyLock<ChatLook> = std::sync::LazyLock::new(ChatLook::default);
        cx.try_global::<Self>().unwrap_or(&DEFAULT)
    }

    #[must_use]
    pub fn items(&self, spot: Spot) -> &[Item] {
        match spot {
            Spot::Top => &self.top,
            Spot::BottomStart => &self.bottom_start,
            Spot::BottomEnd => &self.bottom_end,
        }
    }

    fn items_mut(&mut self, spot: Spot) -> &mut Vec<Item> {
        match spot {
            Spot::Top => &mut self.top,
            Spot::BottomStart => &mut self.bottom_start,
            Spot::BottomEnd => &mut self.bottom_end,
        }
    }

    /// The items in no spot.
    #[must_use]
    pub fn hidden(&self) -> Vec<Item> {
        let shown = |item: &Item| {
            Spot::ALL
                .iter()
                .any(|spot| self.items(*spot).contains(item))
        };
        Item::ALL.into_iter().filter(|item| !shown(item)).collect()
    }

    /// `item` moved to `spot`, before `before` or at its end.
    #[must_use]
    pub fn moved(&self, item: Item, spot: Spot, before: Option<Item>) -> Self {
        let mut look = self.taken_out(item);
        let items = look.items_mut(spot);
        let at = before
            .and_then(|before| items.iter().position(|it| *it == before))
            .unwrap_or(items.len());
        items.insert(at, item);
        look
    }

    /// The color the user gave `brand`, if any.
    #[must_use]
    pub fn color(&self, brand: Brand) -> Option<u32> {
        self.colors.get(&brand).copied()
    }

    #[must_use]
    pub fn colored(&self, brand: Brand, color: Option<u32>) -> Self {
        let mut look = self.clone();
        match color {
            Some(color) => look.colors.insert(brand, color),
            None => look.colors.remove(&brand),
        };
        look
    }

    /// The items where they are unless moved, all else as it is.
    #[must_use]
    pub fn with_usual_layout(&self) -> Self {
        Self {
            usage: self.usage,
            colors: self.colors.clone(),
            ..Self::default()
        }
    }

    /// A hidden `item` back in its usual bar, before what follows it there.
    #[must_use]
    pub fn with(&self, item: Item) -> Self {
        let usual = Self::default();
        let Some((spot, at)) = usual.place(item) else {
            return self.clone();
        };
        let after = &usual.items(spot)[at + 1..];
        let next = after.iter().find(|it| self.items(spot).contains(it));
        self.moved(item, spot, next.copied())
    }

    /// With the items that are never hidden.
    #[must_use]
    pub fn complete(&self) -> Self {
        let missing = self.hidden().into_iter().filter(|it| it.is_always_shown());
        missing.fold(self.clone(), |look, item| look.with(item))
    }

    /// Where `item` sits and its place there.
    #[must_use]
    pub fn place(&self, item: Item) -> Option<(Spot, usize)> {
        Spot::ALL.into_iter().find_map(|spot| {
            let at = self.items(spot).iter().position(|it| *it == item)?;
            Some((spot, at))
        })
    }

    /// `item` one place earlier, or later with `later`, in its spot.
    #[must_use]
    pub fn shifted(&self, item: Item, later: bool) -> Self {
        let mut look = self.clone();
        let Some((spot, at)) = self.place(item) else {
            return look;
        };
        let items = look.items_mut(spot);
        let to = if later { at + 1 } else { at.wrapping_sub(1) };
        if to < items.len() {
            items.swap(at, to);
        }
        look
    }

    /// `item` hidden, unless it is always shown.
    #[must_use]
    pub fn without(&self, item: Item) -> Self {
        if item.is_always_shown() {
            return self.clone();
        }
        self.taken_out(item)
    }

    fn taken_out(&self, item: Item) -> Self {
        let mut look = self.clone();
        for spot in Spot::ALL {
            look.items_mut(spot).retain(|it| *it != item);
        }
        look
    }
}

#[cfg(test)]
mod tests;
