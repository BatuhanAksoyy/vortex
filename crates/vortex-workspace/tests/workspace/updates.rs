//! A newer Vortex found on its own: the gear's dot and its panel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::TestAppContext;
use vortex_update::{Release, Version};

use super::super::project::*;

/// Set once the first look at GitHub failed.
static FAILED_ONCE: AtomicBool = AtomicBool::new(false);

/// Fails first, as when Vortex starts before the network is up.
fn newer_after_a_failure() -> anyhow::Result<Release> {
    if !FAILED_ONCE.swap(true, Ordering::SeqCst) {
        anyhow::bail!("the network is down");
    }
    Ok(Release {
        version: Version::parse("99.0.0").expect("a version"),
        notes: String::new(),
        page: String::new(),
        download: None,
    })
}

#[gpui_kit::test]
fn a_newer_release_is_offered_at_the_gear_on_its_own(cx: &mut TestAppContext) {
    cx.update(|cx| vortex_workspace::watch_updates_with(newer_after_a_failure, cx));
    let dir = project();
    let (window, _) = open_workspace(cx, dir.path().to_path_buf());
    let window = window.into();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert!(
        !has(cx, window, "activity-settings-dot"),
        "the first look failed"
    );
    cx.executor().advance_clock(Duration::from_mins(5));
    cx.run_until_parked();
    assert!(has(cx, window, "activity-settings-dot"), "tried again soon");
    assert!(has(cx, window, "update-panel-content"));
}
