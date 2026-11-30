//! How much of an account's session window each chat used. The plan
//! reports one number for every session of the account, so the chats on
//! one account keep one ledger: each rise of that number is counted once,
//! when the first report shows it, and split among the chats whose
//! requests ran since the report before. A chat idle meanwhile gets none of
//! it, and two chats running at once are not both given all of it. The
//! split is even, so the panel says "about".

use std::{
    collections::HashMap,
    time::{Duration, SystemTime},
};

use gpui_kit::{App, EntityId, Global};
use vortex_agent::UsageWindow;

/// Reset times this close are the same window, reported twice.
const SAME_WINDOW: Duration = Duration::from_mins(1);

/// Whose session window: the harness and the added account; `None` is the
/// usual sign-in.
pub type AccountKey = (&'static str, Option<String>);

#[derive(Default)]
pub struct Ledger {
    accounts: HashMap<AccountKey, Account>,
}

#[derive(Default)]
struct Account {
    /// The window counted in, by when it resets, and its last percent.
    last: Option<(Option<SystemTime>, u8)>,
    /// The chats with a request since the last report; `true` once the
    /// chat's turn ended, so the next report is its last.
    counting: HashMap<EntityId, bool>,
    /// In hundredths of a percent, so an even split keeps its remainders.
    used: HashMap<EntityId, u32>,
}

impl Global for Ledger {}

impl Ledger {
    /// A request of `chat`'s started.
    pub fn request_started(&mut self, key: AccountKey, chat: EntityId) {
        let account = self.accounts.entry(key).or_default();
        account.counting.insert(chat, false);
    }

    /// `chat`'s turn ended: the next report closes its count.
    pub fn turn_ended(&mut self, key: &AccountKey, chat: EntityId) {
        let counting = self
            .accounts
            .get_mut(key)
            .and_then(|account| account.counting.get_mut(&chat));
        if let Some(ending) = counting {
            *ending = true;
        }
    }

    /// The account's session window as a chat on it was told.
    pub fn reported(&mut self, key: AccountKey, window: Option<UsageWindow>) {
        let Some(window) = window else {
            return;
        };
        let account = self.accounts.entry(key).or_default();
        match account.last {
            Some((resets, percent)) if same_window(resets, window.resets_at) => {
                if window.percent >= percent {
                    account.split(window.percent - percent);
                } else if resets.is_some() {
                    // Another chat's process may tell what it was told
                    // before the last report; the window never goes down.
                    return;
                } else {
                    // A window that says no reset time went down: a new one.
                    account.used.clear();
                }
            }
            _ => account.used.clear(),
        }
        account.last = Some((window.resets_at, window.percent));
        account.counting.retain(|_, ending| !*ending);
    }

    /// About how many percent of the window `chat` used, once it used any.
    pub fn share(&self, key: &AccountKey, chat: EntityId) -> Option<u8> {
        let used = self.accounts.get(key)?.used.get(&chat)?;
        let percent = u8::try_from((used + 50) / 100).unwrap_or(100).min(100);
        (percent > 0).then_some(percent)
    }

    /// Forgets a chat that closed.
    pub fn forget(&mut self, chat: EntityId) {
        for account in self.accounts.values_mut() {
            account.counting.remove(&chat);
            account.used.remove(&chat);
        }
    }
}

impl Account {
    fn split(&mut self, rise: u8) {
        let chats = u32::try_from(self.counting.len()).unwrap_or(u32::MAX);
        if rise == 0 || chats == 0 {
            return;
        }
        let each = u32::from(rise) * 100 / chats;
        for chat in self.counting.keys() {
            *self.used.entry(*chat).or_default() += each;
        }
    }
}

fn same_window(a: Option<SystemTime>, b: Option<SystemTime>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let gap = a.duration_since(b).or_else(|_| b.duration_since(a));
            gap.is_ok_and(|gap| gap < SAME_WINDOW)
        }
        (None, None) => true,
        _ => false,
    }
}

/// The app's ledger.
pub fn ledger(cx: &mut App) -> &mut Ledger {
    cx.default_global::<Ledger>()
}

/// About how much of its account's window `chat` used.
pub fn share(cx: &App, key: &AccountKey, chat: EntityId) -> Option<u8> {
    cx.try_global::<Ledger>()?.share(key, chat)
}

#[cfg(test)]
mod tests;
