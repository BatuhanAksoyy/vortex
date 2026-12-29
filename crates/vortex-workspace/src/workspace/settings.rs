//! The settings page over the panels and chats, and the gear at the
//! activity bar's foot that opens it and its neighbours.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Context, Entity, Focusable as _, MouseButton, Pixels, TestSupportExt as _,
    WeakEntity, Window, anchored,
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, FocusTrapElement as _, Icon, Sizable as _, Size, TITLE_BAR_HEIGHT,
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
        notification::Notification,
    },
    deferred, div, point, px,
};
use serde_json::Value;
use vortex_settings::{Scope, ThemeMode};

use super::Workspace;
use crate::{
    commands::{ShowCommands, ShowSettings},
    settings_page::{SettingsPage, SettingsPageEvent},
};

/// Wide enough for a setting's text beside its control.
const DIALOG_WIDTH: f32 = 920.;
/// No taller in a large window, where it would be mostly empty.
const DIALOG_HEIGHT: f32 = 800.;
const DIALOG_MARGIN: f32 = 24.;
const DIM: f32 = 0.5;

impl Workspace {
    /// Shows the settings page, or closes it when it is shown.
    pub fn toggle_settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_page.is_some() {
            self.close_settings_page(cx);
        } else {
            self.open_settings_page(window, cx);
        }
    }

    pub fn open_settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_picker(window, cx);
        if let Some((page, _)) = &self.settings_page {
            page.focus_handle(cx).focus(window, cx);
            return;
        }
        let layers = match vortex_settings::Layers::read(self.shown_root.as_deref(), Value::Null) {
            Ok(layers) => layers,
            Err(error) => {
                let error = format!("Cannot read the settings: {error:#}");
                window.push_notification(Notification::error(error), cx);
                return;
            }
        };
        self.shortcuts_page = None;
        let backends: Vec<_> = self.backends.iter().cloned().collect();
        let root = self.shown_root.clone();
        let page = cx.new(|cx| {
            SettingsPage::new(layers, window, cx).with_harnesses(backends, root.as_deref(), cx)
        });
        let events = cx.subscribe_in(&page, window, Self::on_settings_page);
        page.focus_handle(cx).focus(window, cx);
        self.settings_page = Some((page, events));
        cx.notify();
    }

    fn on_settings_page(
        &mut self,
        _: &Entity<SettingsPage>,
        event: &SettingsPageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SettingsPageEvent::Changed) {
            self.reload_config(window, cx);
            return;
        }
        // Everything else shows in the window, under this dialog.
        if self.settings_page.take().is_some() {
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
        match event {
            SettingsPageEvent::Changed | SettingsPageEvent::Close => {}
            SettingsPageEvent::OpenSettingsFile(scope) => {
                self.open_settings_file(*scope, window, cx);
            }
            SettingsPageEvent::OpenFile { path, line } => {
                let line = line.and_then(|line| u32::try_from(line.saturating_sub(1)).ok());
                self.open_absolute_at(path.clone(), line, window, cx);
            }
            SettingsPageEvent::PairPhone => Self::open_remote_setup(window, cx),
            SettingsPageEvent::OpenCommitSettings(scope) => {
                self.commit_settings(*scope, window, cx);
            }
            SettingsPageEvent::CheckForUpdates => self.check_for_updates(window, cx),
        }
    }

    /// Closes the page with what was typed in it kept.
    pub(super) fn close_settings_page(&self, cx: &mut Context<Self>) {
        if let Some((page, _)) = &self.settings_page {
            page.clone().update(cx, SettingsPage::close);
        }
    }

    pub(super) fn reread_settings_page(&mut self, cx: &mut Context<Self>) {
        let project = self.shown_root.clone();
        if let Some((page, _)) = &self.settings_page {
            page.update(cx, |page, cx| page.reread(project.as_deref(), cx));
        }
    }

    /// The settings or the shortcuts page, whichever is open.
    fn render_settings_page(&self) -> Option<AnyElement> {
        if let Some((page, _)) = &self.shortcuts_page {
            return Some(page.clone().into_any_element());
        }
        let (page, _) = self.settings_page.as_ref()?;
        Some(page.clone().into_any_element())
    }

    /// The open settings or shortcuts page as a dialog over the window
    /// under the title bar, which stays clear for the window's own buttons.
    /// A click beside it closes it, as Escape does.
    pub(super) fn render_settings_dialog(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let page = self.render_settings_page()?;
        let theme = cx.theme();
        let size = window.viewport_size();
        let height = size.height - TITLE_BAR_HEIGHT;
        let dialog = div()
            .id("settings-dialog")
            .test_support()
            .occlude()
            .w((size.width - px(DIALOG_MARGIN * 2.)).min(px(DIALOG_WIDTH)))
            .h((height - px(DIALOG_MARGIN * 2.)).min(px(DIALOG_HEIGHT)))
            .overflow_hidden()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(page);
        // Tab goes round in it, not on to the work it covers.
        let dialog = div()
            .child(dialog)
            .focus_trap("settings-trap", &self.dialog_focus);
        let overlay = div()
            .id("settings-overlay")
            .test_support()
            .occlude()
            .w(size.width)
            .h(height)
            .flex()
            .items_center()
            .justify_center()
            // Darker than the theme's overlay, made for sheets beside the
            // work: here the work is not what is used, the dialog is.
            .bg(gpui_kit::black().opacity(DIM))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_shortcuts_page(window, cx);
                    this.close_settings_page(cx);
                }),
            )
            .child(dialog);
        Some(
            deferred(
                anchored()
                    .position(point(px(0.), TITLE_BAR_HEIGHT))
                    .child(overlay),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// The gear, sized like the activity bar's buttons, with a dot while an
    /// update waits and the updates' panel beside it toward the panels.
    pub(super) fn render_gear(
        button: Pixels,
        icon: Pixels,
        right: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let dot = Self::update_waiting(cx).then(|| {
            div()
                .id("activity-settings-dot")
                .test_support()
                .absolute()
                .top(button * 0.18)
                .right(button * 0.18)
                .size(px(7.))
                .rounded_full()
                .bg(cx.theme().primary)
        });
        div()
            .relative()
            .child(Self::render_gear_button(button, icon, cx))
            .children(dot)
            .children(Self::render_update_panel(
                if right {
                    Anchor::BottomRight
                } else {
                    Anchor::BottomLeft
                },
                cx,
            ))
    }

    fn render_gear_button(
        button: Pixels,
        icon: Pixels,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let mode = crate::config::settings(cx).theme.mode;
        Button::new("activity-settings")
            .ghost()
            .size(button)
            .p_0()
            .child(Icon::new(Lucide::Settings).with_size(Size::Size(icon)))
            .tooltip("Manage")
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, cx| {
                let menu = menu.min_w(px(220.));
                let menu = menu
                    .menu("Show all commands", Box::new(ShowCommands))
                    .separator()
                    .item(
                        item("Settings", &view, Workspace::open_settings_page)
                            .action(Box::new(ShowSettings)),
                    )
                    .item(item("Settings file", &view, Workspace::open_user_settings))
                    .item(item(
                        "Keyboard shortcuts",
                        &view,
                        Workspace::open_shortcuts_page,
                    ))
                    .separator()
                    .label("Color theme");
                let menu = [
                    (ThemeMode::System, "system", "System"),
                    (ThemeMode::Light, "light", "Light"),
                    (ThemeMode::Dark, "dark", "Dark"),
                ]
                .into_iter()
                .fold(menu, |menu, (shown, value, label)| {
                    menu.item(theme_item(label, value, shown == mode, &view))
                });
                menu.separator()
                    .item(Workspace::update_menu_item(&view, cx))
            })
    }

    /// The dialog that sets remote control up and pairs a phone.
    pub(crate) fn open_remote_setup(window: &mut Window, cx: &mut Context<Self>) {
        crate::remote_dialog::open(window, cx.entity().downgrade(), cx);
    }

    /// Sets `theme.mode` for every project, as the settings page would.
    fn set_theme_mode(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = ["theme", "mode"];
        let written = vortex_settings::Layers::read(None, Value::Null)
            .and_then(|mut layers| layers.set(Scope::Global, &key, Some(value.into())));
        match written {
            Ok(()) => self.reload_config(window, cx),
            Err(error) => {
                let error = format!("Cannot change the theme: {error:#}");
                window.push_notification(Notification::error(error), cx);
            }
        }
    }
}

fn item(
    label: &'static str,
    view: &WeakEntity<Workspace>,
    act: fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = view.update(cx, |this, cx| act(this, window, cx));
    })
}

fn theme_item(
    label: &'static str,
    value: &'static str,
    checked: bool,
    view: &WeakEntity<Workspace>,
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label)
        .checked(checked)
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |this, cx| this.set_theme_mode(value, window, cx));
        })
}
