use std::{path::PathBuf, sync::Arc, time::Duration};

use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, WindowOptions};
use vortex_agent::{Cli, Method};

use super::{CliVersion, Problem, Update};

/// A CLI that is nowhere, whose installer runs `install`.
struct Missing {
    install: &'static str,
}

impl Cli for Missing {
    fn title(&self) -> &'static str {
        "Nothing"
    }

    fn program(&self) -> PathBuf {
        "vortex-tests-nothing".into()
    }

    fn is_native(&self, _: &[&str]) -> bool {
        false
    }

    fn latest(&self, _: &Method) -> anyhow::Result<String> {
        anyhow::bail!("nowhere")
    }

    fn updater(&self, _: &Method) -> Option<(PathBuf, Vec<String>)> {
        None
    }

    fn cask(&self) -> Option<&'static str> {
        None
    }

    fn installer(&self) -> Option<(PathBuf, Vec<String>)> {
        let (shell, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        Some((shell.into(), vec![flag.into(), self.install.into()]))
    }
}

/// Why the installer, run from the panel to its end, failed.
async fn why(cx: &mut TestAppContext, install: &'static str) -> (AnyWindowHandle, Problem) {
    cx.update(gpui_kit::init);
    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| CliVersion::new(Arc::new(Missing { install }), cx))
        })
        .expect("window")
    });
    let soon = Duration::from_secs(10);
    let checked = view.clone();
    cx.wait_for(window, soon, move |_, cx| checked.read(cx).missing)
        .await;
    view.update(cx, CliVersion::show_install);
    let run = view.clone();
    cx.wait_for(window, soon, move |_, cx| {
        matches!(run.read(cx).update, Update::Failed(_))
    })
    .await;
    let update = view.read_with(cx, |view, _| view.update.clone());
    match update {
        Update::Failed(why) => (window, why),
        _ => unreachable!("waited for it"),
    }
}

#[test]
fn an_unknown_newest_version_is_told_in_plain_words() {
    let raw = "cannot read https://example.com: curl: (22) 404";
    let problem = Problem::unchecked(&anyhow::Error::msg(raw));
    assert_eq!(problem.words, "Couldn't check for a newer version.");
    assert_eq!(problem.details.as_deref(), Some(raw));
}

#[gpui_kit::test]
async fn an_install_that_leaves_no_program_did_not_finish(cx: &mut TestAppContext) {
    let (_, why) = why(cx, "exit 0").await;
    assert!(
        why.words.starts_with("The install did not finish"),
        "{why:?}"
    );
}

#[gpui_kit::test]
async fn what_a_failed_download_said_is_behind_a_button(cx: &mut TestAppContext) {
    let said = if cfg!(windows) {
        "echo curl: (6) Could not resolve host: example.com& exit 1"
    } else {
        "echo 'curl: (6) Could not resolve host: example.com'; exit 1"
    };
    let (window, why) = why(cx, said).await;
    assert!(why.words.starts_with("Could not reach"), "{why:?}");
    let shown = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find("cli-version-said").is_some()
        })
        .expect("window")
    };
    assert!(!shown(cx));
    cx.update_window(window, |_, window, cx| {
        window.click("cli-version-details", cx);
    })
    .expect("window");
    assert!(shown(cx));
}
