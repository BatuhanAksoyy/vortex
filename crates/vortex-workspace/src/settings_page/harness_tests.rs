use std::{cell::RefCell, path::Path, rc::Rc, sync::Arc, sync::Mutex};

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Bounds, TestAppContext, WindowBounds, WindowHandle, WindowOptions, px, size,
};
use serde_json::{Value, json};
use vortex_agent::{
    AgentBackend, FieldKind, HarnessField, HarnessSettings, HookScope, PastMessage, PastSession,
    Pending, Session, SessionSpec, SignIn, StandingRule,
};

use super::SettingsPage;

/// A harness whose settings live in memory; it records what was written.
#[derive(Clone, Default)]
struct Harness {
    values: Arc<Mutex<Vec<(String, Value)>>>,
    allowed: Arc<Mutex<Vec<StandingRule>>>,
    reads: Rc<RefCell<usize>>,
}

impl AgentBackend for Harness {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn spawn(&self, _: SessionSpec) -> anyhow::Result<Session> {
        anyhow::bail!("no sessions")
    }

    fn sign_in(&self, _: Vec<(String, String)>) -> anyhow::Result<SignIn> {
        anyhow::bail!("no sign-in")
    }

    fn past_sessions(&self, _: &Path) -> Pending<Vec<PastSession>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn past_messages(&self, _: &Path, _: &str) -> Pending<Vec<PastMessage>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn harness_settings(&self, _: &Path) -> Pending<HarnessSettings> {
        *self.reads.borrow_mut() += 1;
        let values = self.values.lock().expect("values").clone();
        let value = |key: &str| {
            let found = values.iter().rev().find(|(set, _)| set == key);
            found.map_or(Value::Null, |(_, value)| value.clone())
        };
        let fields = vec![
            HarnessField {
                key: "model".into(),
                about: Some("The model new threads use.".into()),
                kind: FieldKind::Text,
                value: value("model"),
                set: !value("model").is_null(),
                set_elsewhere: None,
            },
            HarnessField {
                key: "sandbox_mode".into(),
                about: None,
                kind: FieldKind::Choice(vec!["read-only".into()]),
                value: json!("read-only"),
                set: true,
                set_elsewhere: Some(".codex/config.toml".into()),
            },
        ];
        let allowed = self.allowed.lock().expect("allowed").clone();
        Box::pin(async move { Ok(HarnessSettings { fields, allowed }) })
    }

    fn set_harness_setting(&self, _: &Path, key: String, value: Option<Value>) -> Pending<()> {
        let values = self.values.clone();
        Box::pin(async move {
            values
                .lock()
                .expect("values")
                .push((key, value.unwrap_or(Value::Null)));
            Ok(())
        })
    }

    fn forget_rule(&self, _: &Path, rule: StandingRule) -> Pending<()> {
        let allowed = self.allowed.clone();
        Box::pin(async move {
            let mut allowed = allowed.lock().expect("allowed");
            allowed.retain(|kept| *kept != rule);
            Ok(())
        })
    }
}

fn page(cx: &mut TestAppContext, harness: &Harness) -> WindowHandle<SettingsPage> {
    cx.update(gpui_kit::init);
    cx.update(crate::config::init);
    let backend: Rc<dyn AgentBackend> = Rc::new(harness.clone());
    let window = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                gpui_kit::Point::default(),
                size(px(1000.), px(800.)),
            ))),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let layers = vortex_settings::Layers::read(None, Value::Null).expect("layers");
                SettingsPage::new(layers, window, cx).with_harnesses([backend], None, cx)
            })
        })
        .expect("window")
    });
    cx.run_until_parked();
    window
}

fn shown(cx: &mut TestAppContext, window: WindowHandle<SettingsPage>, label: &str) -> bool {
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.try_find_by_label(label).is_some()
    })
    .expect("window")
}

#[gpui_kit::test]
fn a_harness_has_a_page_of_its_own_settings_and_a_change_is_written(cx: &mut TestAppContext) {
    let harness = Harness::default();
    let window = page(cx, &harness);
    assert_eq!(*harness.reads.borrow(), 1, "read as the settings open");
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-nav-codex", cx);
    })
    .expect("window");
    assert!(shown(cx, window, "model"));
    assert!(
        shown(cx, window, "sandbox_mode: read-only"),
        "set elsewhere, shown"
    );

    let entity = window.entity(cx).expect("page");
    entity.update(cx, |page, cx| {
        page.save_harness(0, "model", Some(json!("gpt-6-luna")), cx);
    });
    cx.run_until_parked();
    let written = harness.values.lock().expect("values").clone();
    assert_eq!(written, [("model".to_owned(), json!("gpt-6-luna"))]);
    assert_eq!(*harness.reads.borrow(), 2, "read again to show the result");
    let value = entity.read_with(cx, |page, _| {
        page.harnesses[0].field("model").map(|f| f.value.clone())
    });
    assert_eq!(value, Some(json!("gpt-6-luna")));
    entity.update(cx, |page, cx| {
        page.read_harness(0, cx);
        let shown = page.harnesses[0].field("model");
        assert!(shown.is_some(), "read again, the rows stay");
    });
    cx.run_until_parked();
    *harness.reads.borrow_mut() -= 1;

    entity.update(cx, |page, cx| {
        page.save_harness(0, "model", Some(json!("gpt-6-luna")), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        harness.values.lock().expect("values").len(),
        1,
        "an unchanged value is not written"
    );
    for _ in 0..2 {
        entity.update(cx, |page, cx| page.save_harness(0, "model", None, cx));
        cx.run_until_parked();
    }
    let written = harness.values.lock().expect("values").clone();
    assert_eq!(
        written.last(),
        Some(&("model".to_owned(), Value::Null)),
        "taken out"
    );
    assert_eq!(written.len(), 2, "taken out once: {written:?}");
}

#[gpui_kit::test]
fn a_rule_given_to_a_harness_is_listed_and_can_be_taken_back(cx: &mut TestAppContext) {
    let harness = Harness::default();
    let rule = |rule: &str, kept_in| StandingRule {
        rule: rule.into(),
        kept_in,
    };
    let set = vec![
        rule("Bash(npm test:*)", Some(HookScope::Project)),
        rule("WebFetch(domain:docs.rs)", None),
    ];
    harness.allowed.lock().expect("allowed").clone_from(&set);
    let window = page(cx, &harness);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-nav-codex", cx);
    })
    .expect("window");
    let tests = "Every command that starts with `npm test`";
    assert!(shown(cx, window, tests));
    cx.update_window(window.into(), |_, window, cx| {
        assert!(
            window
                .try_find(("harness-allowed-remove", 1_usize))
                .is_none(),
            "an administrator's"
        );
        window.click(("harness-allowed-remove", 0_usize), cx);
    })
    .expect("window");
    cx.run_until_parked();
    assert_eq!(*harness.allowed.lock().expect("allowed"), set[1..]);
    assert!(!shown(cx, window, tests));
    assert!(shown(cx, window, "Reading pages on docs.rs"));
}
