use std::{cell::Cell, path::Path, rc::Rc};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, Bounds, Entity, Focusable as _, TestAppContext, Window, WindowBounds,
    WindowHandle, WindowOptions, px, size,
};
use serde_json::{Value, json};
use vortex_settings::Scope;

use super::{SettingsPage, SettingsPageEvent};

struct Shown {
    window: WindowHandle<SettingsPage>,
    page: Entity<SettingsPage>,
    changes: Rc<Cell<usize>>,
    file: std::path::PathBuf,
}

impl Shown {
    fn update<T>(
        &self,
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut Window, &mut App) -> T,
    ) -> T {
        let done = cx.update_window(self.window.into(), |_, window, cx| {
            window.render_frame(cx);
            act(window, cx)
        });
        cx.run_until_parked();
        done.expect("window")
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        self.update(cx, |window, cx| window.click(id, cx));
    }

    fn has(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        self.update(cx, |window, _| window.try_find(id).is_some())
    }

    fn label(&self, cx: &mut TestAppContext, id: &'static str) -> String {
        self.update(cx, |window, _| {
            window.find(id).label().unwrap_or_default().to_owned()
        })
    }

    /// What the project's file sets at `section`.
    fn written(&self, section: &str) -> Value {
        let layer = vortex_settings::read_layer(&self.file).expect("read");
        layer.get(section).cloned().unwrap_or_default()
    }
}

/// The page alone in a window, on the project tab, so nothing is written to
/// the user's own settings.
fn open(cx: &mut TestAppContext, root: &Path) -> Shown {
    cx.update(gpui_kit::init);
    cx.update(crate::appearance::register_themes);
    cx.update(crate::config::init);
    let layers = vortex_settings::Layers::read(Some(root), Value::Null).expect("layers");
    let window = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                gpui_kit::Point::default(),
                size(px(1000.), px(900.)),
            ))),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let mut page = SettingsPage::new(layers, window, cx);
                page.pick_scope(Scope::Project, cx);
                page
            })
        })
        .expect("window")
    });
    let page = window.entity(cx).expect("page");
    let changes = Rc::new(Cell::new(0));
    let counted = changes.clone();
    cx.update(|cx| {
        cx.subscribe(&page, move |_, event: &SettingsPageEvent, _| {
            if matches!(event, SettingsPageEvent::Changed) {
                counted.set(counted.get() + 1);
            }
        })
        .detach();
    });
    cx.run_until_parked();
    Shown {
        window,
        page,
        changes,
        file: root.join(".vortex/settings.json"),
    }
}

const SIZE_BOX: &str = "setting-box-ui.font_size";
const SIZE_ABOUT: &str = "setting-about-ui.font_size";

/// Types `text` over what the font size's box holds.
fn type_size(shown: &Shown, cx: &mut TestAppContext, text: &str) {
    shown.click(cx, SIZE_BOX);
    shown.update(cx, |window, cx| {
        window.press("ctrl-a", cx);
        window.input(text, cx);
    });
}

#[gpui_kit::test]
fn a_number_is_written_once_it_is_typed_out(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let shown = open(cx, dir.path());
    type_size(&shown, cx, "17");
    assert_eq!(shown.changes.get(), 0, "1 is not applied on the way to 17");
    shown.update(cx, |window, cx| window.press("enter", cx));
    assert_eq!(shown.written("ui")["font_size"], json!(17));
    assert_eq!(shown.changes.get(), 1);
    assert_eq!(
        shown.label(cx, SIZE_ABOUT),
        "Every part of the interface scales with it. Default: 14."
    );

    type_size(&shown, cx, "500");
    shown.update(cx, |window, cx| window.press("enter", cx));
    assert_eq!(shown.changes.get(), 1, "a value out of range is refused");
    let why = shown.label(cx, SIZE_ABOUT);
    assert!(why.starts_with("Not saved: "), "{why}");

    shown.update(cx, |window, cx| window.press("escape", cx));
    assert!(!shown.label(cx, SIZE_ABOUT).starts_with("Not saved"));
    assert_eq!(shown.written("ui")["font_size"], json!(17));

    type_size(&shown, cx, "18");
    shown.page.update(cx, SettingsPage::close);
    assert_eq!(
        shown.written("ui")["font_size"],
        json!(18),
        "kept as the page closes"
    );
}

#[gpui_kit::test]
fn a_page_is_reset_and_the_reset_taken_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let shown = open(cx, dir.path());
    assert!(!shown.has(cx, "settings-reset"), "nothing to reset yet");
    type_size(&shown, cx, "17");
    shown.update(cx, |window, cx| window.press("enter", cx));
    shown.click(cx, "theme-Vortex Light");
    assert!(shown.written("theme").is_null(), "the theme in use already");

    shown.click(cx, "settings-reset");
    assert!(shown.written("ui").is_null());
    shown.click(cx, "settings-undo");
    assert_eq!(shown.written("ui")["font_size"], json!(17));

    shown.click(cx, "setting-reset-ui.font_size");
    assert!(shown.written("ui").is_null());
}

#[gpui_kit::test]
fn a_file_with_a_mistake_is_told_and_can_be_opened_there(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join(".vortex/settings.json");
    std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
    std::fs::write(
        &file,
        "{\n  \"ui\": { \"font_size\": 16 }\n  \"editor\": {}\n}\n",
    )
    .expect("write");
    let shown = open(cx, dir.path());
    let opened = Rc::new(Cell::new(None));
    let seen = opened.clone();
    cx.update(|cx| {
        cx.subscribe(&shown.page, move |_, event: &SettingsPageEvent, _| {
            if let SettingsPageEvent::OpenFile { line, .. } = event {
                seen.set(*line);
            }
        })
        .detach();
    });
    let told = shown.update(cx, |window, _| {
        let band = window.find(("settings-broken", 0_usize));
        band.label().unwrap_or_default().to_owned()
    });
    assert!(told.contains("has a mistake on line 3"), "{told}");
    shown.update(cx, |window, cx| {
        window.click(("settings-broken-open", 0_usize), cx);
    });
    assert_eq!(opened.get(), Some(3));

    std::fs::write(&file, "{}\n").expect("write");
    let root = dir.path().to_owned();
    shown
        .page
        .update(cx, |page, cx| page.reread(Some(&root), cx));
    let band = shown.update(cx, |window, _| {
        window.try_find(("settings-broken", 0_usize))
    });
    assert!(band.is_none(), "put right");
}

#[gpui_kit::test]
fn the_pages_are_reached_with_the_arrows_and_found_by_a_search(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let shown = open(cx, dir.path());
    shown.click(cx, "settings-nav-appearance");
    shown.page.update(cx, |page, cx| {
        assert_eq!(
            page.nav.page,
            super::nav::Page::Section(vortex_settings::Section::Appearance)
        );
        cx.notify();
    });
    shown.update(cx, |window, cx| window.press("down", cx));
    assert!(shown.has(cx, "settings-preview-editor"));

    shown.click(cx, "settings-search");
    shown.update(cx, |window, cx| window.input("phone", cx));
    assert!(shown.has(cx, "settings-pair-phone"));
    assert!(!shown.has(cx, SIZE_BOX));

    shown.click(cx, "settings-nav-appearance");
    shown.click(cx, "settings-changed");
    assert!(shown.has(cx, "settings-none"), "nothing is changed");
}

#[gpui_kit::test]
fn escape_closes_after_a_button_took_itself_away(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    let shown = open(cx, dir.path());
    let closed = Rc::new(Cell::new(false));
    let seen = closed.clone();
    cx.update(|cx| {
        cx.subscribe(&shown.page, move |_, event: &SettingsPageEvent, _| {
            seen.set(seen.get() || matches!(event, SettingsPageEvent::Close));
        })
        .detach();
    });
    type_size(&shown, cx, "17");
    shown.update(cx, |window, cx| window.press("enter", cx));
    shown.click(cx, "setting-reset-ui.font_size");
    shown.update(cx, |window, cx| {
        let within = shown.page.focus_handle(cx).contains_focused(window, cx);
        assert!(within, "the page keeps the keys");
        window.press("escape", cx);
    });
    assert!(closed.get());
}

#[gpui_kit::test]
fn a_theme_that_is_not_there_is_refused_with_those_that_are(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::appearance::register_themes);
    cx.update(|cx| {
        let refused = crate::config::check("theme.dark", &json!("Nope"), cx);
        let why = refused.expect_err("no such theme").to_string();
        assert!(why.contains("Vortex Dark"), "{why}");
        assert!(!why.contains("Vortex Light"), "of the mode: {why}");
        assert!(crate::config::check("theme.dark", &json!("Vortex Dark"), cx).is_ok());
        let program = json!("/no/such/program");
        assert!(crate::config::check("agents.codex_path", &program, cx).is_err());
        assert!(crate::config::check("agents.codex_path", &json!(""), cx).is_ok());
    });
}
