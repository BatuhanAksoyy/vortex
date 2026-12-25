//! A plan's limits in words: what each one is called wherever it shows, how
//! soon it starts over, and whether it lasts at the pace it is used.

use std::time::{Duration, SystemTime};

use vortex_agent::{Usage, UsageWindow};

use crate::clock;

const SESSION: Duration = Duration::from_hours(5);
const WEEK: u16 = 7;
/// Before this part of a window is gone, a single long turn throws the pace.
const TOO_EARLY: u8 = 10;
/// How full a limit is once it asks for the user's attention.
pub const NEAR: u8 = 80;

/// One limit as it was last reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanLimit {
    pub window: UsageWindow,
    /// How many days it spans; `None` is the five-hour one.
    days: Option<u16>,
}

impl PlanLimit {
    pub fn session(usage: &Usage) -> Option<Self> {
        let window = usage.session?;
        Some(Self { window, days: None })
    }

    pub fn long(usage: &Usage) -> Option<Self> {
        let window = usage.weekly?;
        Some(Self {
            window,
            days: Some(usage.long_window_days.unwrap_or(WEEK)),
        })
    }

    /// The limits `usage` tells of, the five-hour one first.
    pub fn all(usage: &Usage) -> impl Iterator<Item = Self> + use<> {
        [Self::session(usage), Self::long(usage)]
            .into_iter()
            .flatten()
    }

    /// Those that did not start over since they were reported.
    pub fn standing(usage: &Usage, now: SystemTime) -> impl Iterator<Item = Self> + use<> {
        Self::all(usage).filter(move |limit| !limit.window.is_over(now))
    }

    /// What it is called: "5-hour limit", "Weekly limit".
    pub fn name(self) -> String {
        match self.days {
            None => "5-hour limit".to_owned(),
            Some(WEEK) => "Weekly limit".to_owned(),
            Some(28..=31) => "Monthly limit".to_owned(),
            Some(days) => format!("{days}-day limit"),
        }
    }

    /// Its name where there is room for a mark alone: `5h`, `7d`.
    pub fn mark(self) -> String {
        self.days
            .map_or_else(|| "5h".to_owned(), |days| format!("{days}d"))
    }

    pub fn percent(self) -> u8 {
        self.window.percent.min(100)
    }

    fn length(self) -> Duration {
        self.days.map_or(SESSION, |days| {
            Duration::from_hours(24).saturating_mul(days.into())
        })
    }

    /// When it starts over: "Resets in 2h 18m (19:19)", or that it has.
    pub fn resets(self, now: SystemTime) -> Option<String> {
        let at = self.window.resets_at?;
        let label = clock::reset_label(at, now);
        let Ok(wait) = at.duration_since(now) else {
            return Some(format!("Reset {label}; no newer number yet"));
        };
        Some(format!("Resets in {} ({label})", clock::wait(wait)))
    }

    /// How much of its time is gone, in whole percent: what would be used by
    /// now at an even pace.
    pub fn even_pace(self, now: SystemTime) -> Option<u8> {
        let left = self.window.resets_at?.duration_since(now).ok()?;
        let gone = self.length().checked_sub(left)?;
        let percent = gone.as_secs() * 100 / self.length().as_secs();
        u8::try_from(percent).ok()
    }

    /// When it is used up at the pace so far, if that is before it starts
    /// over.
    pub fn runs_out(self, now: SystemTime) -> Option<SystemTime> {
        let even = self.even_pace(now)?;
        let used = self.percent();
        if even < TOO_EARLY || used <= even || used >= 100 {
            return None;
        }
        let begun = self.window.resets_at?.checked_sub(self.length())?;
        let gone = now.duration_since(begun).ok()?;
        begun.checked_add(gone.saturating_mul(100) / used.into())
    }

    /// Whether it is nearly used up with more of its time to go: 85% on the
    /// last day of a week is no cause for alarm.
    pub fn is_near(self, now: SystemTime) -> bool {
        let used = self.percent();
        used >= NEAR && self.even_pace(now).is_none_or(|even| used > even)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_hours(1);

    fn weekly(percent: u8, left: Duration, now: SystemTime) -> PlanLimit {
        let usage = Usage {
            weekly: Some(UsageWindow {
                percent,
                resets_at: Some(now + left),
            }),
            ..Usage::default()
        };
        PlanLimit::long(&usage).unwrap()
    }

    #[test]
    fn a_limit_is_called_by_its_length() {
        let window = UsageWindow {
            percent: 1,
            resets_at: None,
        };
        let named = |days| {
            let usage = Usage {
                session: Some(window),
                weekly: Some(window),
                long_window_days: days,
                ..Usage::default()
            };
            let long = PlanLimit::all(&usage).last().unwrap();
            (long.name(), long.mark())
        };
        assert_eq!(named(None), ("Weekly limit".into(), "7d".into()));
        assert_eq!(named(Some(30)), ("Monthly limit".into(), "30d".into()));
        assert_eq!(named(Some(14)), ("14-day limit".into(), "14d".into()));
    }

    #[test]
    fn a_reset_says_how_long_it_takes_and_one_that_passed_that_it_did() {
        let now = SystemTime::now();
        let ahead = weekly(5, HOUR * 2 + Duration::from_mins(18), now);
        let said = ahead.resets(now).unwrap();
        assert!(said.starts_with("Resets in 2h 18m ("), "{said}");
        let past = weekly(5, HOUR, now).resets(now + HOUR * 2).unwrap();
        assert!(past.starts_with("Reset "), "{past}");
    }

    #[test]
    fn use_ahead_of_an_even_pace_says_when_it_runs_out() {
        let now = SystemTime::now();
        // Two of seven days gone, 68% used.
        let ahead = weekly(68, HOUR * 24 * 5, now);
        assert_eq!(ahead.even_pace(now), Some(28));
        let out = ahead.runs_out(now).unwrap();
        let wait = out.duration_since(now).unwrap();
        assert!(wait > HOUR * 22 && wait < HOUR * 23, "{wait:?}");
        // On the sixth day the same share lasts.
        assert_eq!(weekly(68, HOUR * 24, now).runs_out(now), None);
    }

    #[test]
    fn the_first_tenth_of_a_window_says_nothing_of_the_pace() {
        let now = SystemTime::now();
        assert_eq!(weekly(9, HOUR * 167, now).runs_out(now), None);
    }

    #[test]
    fn a_nearly_full_limit_is_no_alarm_when_its_time_is_nearly_gone() {
        let now = SystemTime::now();
        assert!(weekly(85, HOUR * 24 * 3, now).is_near(now));
        assert!(!weekly(85, HOUR * 5, now).is_near(now));
        assert!(!weekly(60, HOUR * 24 * 5, now).is_near(now));
    }
}
