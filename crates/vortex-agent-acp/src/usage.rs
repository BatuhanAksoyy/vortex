//! Antigravity's quota, read from `agy usage --json`: the ACP session does
//! not report it.

use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use anyhow::{Context as _, bail};
use async_process::{Command, Stdio};
use jiff::Timestamp;
use serde_json::Value;
use vortex_agent::{Limited, Usage, UsageWindow};
use vortex_sys::NoConsole as _;

use crate::content::array;

const TIMEOUT: Duration = Duration::from_secs(20);

/// The quota the chat's `model` draws on: the models share a limit within a
/// group, and Claude and Gemini models are in different ones.
///
/// # Errors
/// When the program fails, is too slow, or says something else than JSON.
pub async fn read(program: &Path, model: Option<String>) -> anyhow::Result<Usage> {
    let mut command = Command::new(program);
    command.no_console();
    command
        .args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for var in vortex_agent::PARENT_SESSION_VARS {
        command.env_remove(var);
    }
    let running = std::pin::pin!(command.output());
    let timer = std::pin::pin!(async_io::Timer::after(TIMEOUT));
    let futures::future::Either::Left((output, _)) = futures::future::select(running, timer).await
    else {
        bail!("`agy usage` took too long");
    };
    let output = output.with_context(|| format!("cannot start {}", program.display()))?;
    let text = String::from_utf8_lossy(&output.stdout);
    parse(&text, model.as_deref()).context("`agy usage` gave no quota")
}

fn parse(text: &str, model: Option<&str>) -> Option<Usage> {
    let report: Value = serde_json::from_str(text).ok()?;
    let groups = array(&report["command"]["data"]["groups"]);
    let own = groups.iter().filter(|group| {
        model.is_some_and(|name| {
            group["description"]
                .as_str()
                .is_some_and(|d| d.contains(name))
        })
    });
    let mut chosen: Vec<&Value> = own.collect();
    if chosen.is_empty() {
        // Without the model's group, the tightest limit of any is the one
        // that could stop a message.
        chosen = groups.iter().collect();
    }
    let buckets: Vec<&Value> = chosen
        .iter()
        .flat_map(|group| array(&group["buckets"]))
        .collect();
    let session = tightest(&buckets, "5h");
    let weekly = tightest(&buckets, "weekly");
    if session.is_none() && weekly.is_none() {
        return None;
    }
    let reached = [session, weekly]
        .into_iter()
        .flatten()
        .filter(|window| window.percent >= 100)
        .map(|window| window.resets_at)
        .max();
    Some(Usage {
        session,
        weekly,
        long_window_days: None,
        limited: reached.map(|until| Limited { until }),
        whole: true,
    })
}

/// The bucket of `window` with the least left.
fn tightest(buckets: &[&Value], window: &str) -> Option<UsageWindow> {
    buckets
        .iter()
        .filter(|bucket| bucket["window"] == window)
        .filter_map(|bucket| {
            let left = bucket["remaining_fraction"].as_f64()?;
            let resets_at = bucket["reset_time"]
                .as_str()
                .and_then(|time| time.parse::<Timestamp>().ok())
                .map(SystemTime::from);
            Some(UsageWindow {
                percent: percent_used(left),
                resets_at,
            })
        })
        .max_by_key(|window| window.percent)
}

/// Whole percent spent of a limit with `left` (0 to 1) remaining.
fn percent_used(left: f64) -> u8 {
    let used = ((1.0 - left) * 100.0).round();
    (0..=100)
        .find(|percent| f64::from(*percent) >= used)
        .unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = include_str!("../tests/fixtures/antigravity/usage.json");

    #[test]
    fn a_model_draws_on_the_limits_of_its_group() {
        let gemini = parse(REPORT, Some("Gemini Neon")).unwrap();
        let claude = parse(REPORT, Some("Claude Sonnet 5.5")).unwrap();
        assert_ne!(gemini.weekly, claude.weekly);
        assert!(gemini.weekly.unwrap().resets_at.is_some());
        assert!(gemini.session.unwrap().percent <= 100);
    }

    #[test]
    fn an_unknown_model_reads_the_tightest_limits() {
        let any = parse(REPORT, None).unwrap();
        let gemini = parse(REPORT, Some("Gemini Neon")).unwrap();
        let claude = parse(REPORT, Some("Claude Sonnet 5.5")).unwrap();
        assert_eq!(
            any.weekly.unwrap().percent,
            gemini
                .weekly
                .unwrap()
                .percent
                .max(claude.weekly.unwrap().percent)
        );
    }

    #[test]
    fn a_limit_that_is_spent_says_until_when() {
        let spent = r#"{"command":{"data":{"groups":[{"description":"Models within this group: A","buckets":[
            {"window":"5h","remaining_fraction":0.0,"reset_time":"2030-01-01T00:00:00Z"},
            {"window":"weekly","remaining_fraction":0.5,"reset_time":"2030-01-05T00:00:00Z"}]}]}}}"#;
        let usage = parse(spent, Some("A")).unwrap();
        assert_eq!(usage.session.unwrap().percent, 100);
        assert!(usage.limited.is_some_and(|limited| limited.until.is_some()));
        assert_eq!(parse("not json", None), None);
    }
}
