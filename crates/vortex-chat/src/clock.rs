//! Times of day and lengths of time, as the chat words them.

use std::time::{Duration, SystemTime};

/// "15:00" today, "Mon 11:00" on another day, in local time.
pub fn reset_label(at: SystemTime, now: SystemTime) -> String {
    let (at, now) = (local(at), local(now));
    if at.date() == now.date() {
        at.strftime("%H:%M").to_string()
    } else {
        at.strftime("%a %H:%M").to_string()
    }
}

fn local(time: SystemTime) -> jiff::Zoned {
    jiff::Timestamp::try_from(time)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned(jiff::tz::TimeZone::system())
}

/// When a message was sent: "14:32" today, "28 Nov 14:32" earlier this
/// year, "28 Nov 2025 14:32" before.
pub fn sent_label(at: SystemTime, now: SystemTime) -> String {
    let (at, now) = (local(at), local(now));
    let format = if at.date() == now.date() {
        "%H:%M"
    } else if at.year() == now.year() {
        "%-d %b %H:%M"
    } else {
        "%-d %b %Y %H:%M"
    };
    at.strftime(format).to_string()
}

/// When an entry began, to the second: "14:32:05" today, with the day
/// before.
pub fn stamp_label(at: SystemTime, now: SystemTime) -> String {
    let (at, now) = (local(at), local(now));
    let format = if at.date() == now.date() {
        "%H:%M:%S"
    } else {
        "%-d %b %H:%M:%S"
    };
    at.strftime(format).to_string()
}

/// "Saturday, 28 November 2026 at 14:32:05", for a tooltip.
pub fn full_label(at: SystemTime) -> String {
    local(at).strftime("%A, %-d %B %Y at %H:%M:%S").to_string()
}

/// `4m 36s`, or `1.2s` for a short time.
pub fn took(time: Duration) -> String {
    let secs = time.as_secs();
    match secs {
        0..10 => format!("{:.1}s", time.as_secs_f64()),
        10..60 => format!("{secs}s"),
        60..3_600 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3_600, secs / 60 % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_on_another_day_names_the_day() {
        let now = SystemTime::now();
        assert_eq!(reset_label(now, now).len(), "15:00".len());
        let next_week = now + Duration::from_hours(72);
        assert!(reset_label(next_week, now).contains(' '));
    }

    #[test]
    fn a_message_from_another_day_names_the_day_and_another_year_the_year() {
        let now = SystemTime::now();
        assert_eq!(sent_label(now, now).len(), "14:32".len());
        let last_week = now - Duration::from_hours(24 * 8);
        let older = sent_label(last_week, now);
        assert!(
            older.ends_with(&sent_label(last_week, last_week)),
            "{older}"
        );
        let years_ago = now - Duration::from_hours(24 * 800);
        let year = local(years_ago).year().to_string();
        assert!(sent_label(years_ago, now).contains(&year));
    }

    #[test]
    fn a_time_taken_reads_in_its_two_largest_units() {
        assert_eq!(took(Duration::from_millis(1154)), "1.2s");
        assert_eq!(took(Duration::from_secs(16)), "16s");
        assert_eq!(took(Duration::from_secs(276)), "4m 36s");
        assert_eq!(took(Duration::from_secs(3_725)), "1h 2m");
    }
}
