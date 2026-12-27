//! The folders to work in: the page Vortex starts with, and over a chat, how
//! it moves to another project.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable as _, FontWeight,
    SharedString, Subscription, TestSupportExt, WeakEntity, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme, Icon, IconName,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
        menu::{ContextMenuExt as _, PopupMenuItem},
        v_flex,
    },
    div, rems,
};
use vortex_chat::scale::{ScaledButton as _, ScaledText as _};

use crate::project::folder_name;

const WIDTH_REMS: f32 = 36.0;

pub enum ProjectPickerEvent {
    Pick(PathBuf),
    /// Ask for a folder that is not listed.
    Browse,
    /// Keep the folder out of the list; nothing happens to the folder.
    Forget(PathBuf),
    Close,
}

struct Listed {
    folder: PathBuf,
    /// Its drive may not be connected, or it was moved.
    missing: bool,
}

pub struct ProjectPicker {
    folders: Vec<Listed>,
    /// The folder the chat under the page works in; `None` on the start
    /// page, which has nothing to go back to.
    current: Option<PathBuf>,
    /// Where a chat works without a project folder, offered beside them.
    default: Option<PathBuf>,
    /// The row the arrow keys are on.
    marked: usize,
    search: Entity<InputState>,
    _searched: Subscription,
}

impl EventEmitter<ProjectPickerEvent> for ProjectPicker {}

impl ProjectPicker {
    pub fn new(
        folders: Vec<PathBuf>,
        current: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search folders"));
        let searched = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.marked = 0;
                cx.notify();
            }
        });
        let listed = folders.into_iter().map(|folder| Listed {
            missing: !folder.is_dir(),
            folder,
        });
        Self {
            folders: listed.collect(),
            current,
            default: None,
            marked: 0,
            search,
            _searched: searched,
        }
    }

    /// Offers to chat in `default` without picking a project folder.
    #[must_use]
    pub fn offering_default(mut self, default: Option<PathBuf>) -> Self {
        // Already there, it has nothing to offer.
        self.default = default.filter(|folder| self.current.as_ref() != Some(folder));
        self
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }

    /// The folders whose name or place has what is searched for.
    fn matching(&self, cx: &App) -> Vec<&Listed> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let has = |listed: &&Listed| {
            let folder = listed.folder.display().to_string();
            folder.to_lowercase().contains(&query)
        };
        self.folders.iter().filter(has).collect()
    }

    fn mark(&mut self, next: impl FnOnce(usize) -> usize, cx: &mut Context<Self>) {
        let last = self.matching(cx).len().saturating_sub(1);
        self.marked = next(self.marked).min(last);
        cx.stop_propagation();
        cx.notify();
    }

    fn on_enter(&mut self, _: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        let marked = self.matching(cx).get(self.marked).copied();
        match marked {
            Some(listed) if listed.missing => {}
            Some(listed) => cx.emit(ProjectPickerEvent::Pick(listed.folder.clone())),
            None if self.folders.is_empty() => cx.emit(ProjectPickerEvent::Browse),
            None => {}
        }
        cx.stop_propagation();
    }

    fn on_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        self.back(window, cx);
        cx.stop_propagation();
    }

    /// Clears the search first, then leaves the page.
    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
            self.marked = 0;
            cx.notify();
        } else if self.current.is_some() {
            cx.emit(ProjectPickerEvent::Close);
        }
    }

    fn forget(&mut self, folder: &Path, cx: &mut Context<Self>) {
        self.folders.retain(|listed| listed.folder != folder);
        cx.emit(ProjectPickerEvent::Forget(folder.to_owned()));
        cx.notify();
    }

    fn top_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let close = self.current.is_some().then(|| {
            Button::new("projects-close")
                .ghost()
                .control_icon(IconName::Close)
                .tooltip("Close")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ProjectPickerEvent::Close)))
        });
        h_flex()
            .flex_none()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Choose a project folder"),
            )
            .children(self.default.clone().map(|folder| {
                let tip = format!("Start a session in {}", folder.display());
                Button::new("projects-default")
                    .ghost()
                    .control_labelled(Lucide::MessageSquare, "Session without a folder")
                    .tooltip(tip)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(ProjectPickerEvent::Pick(folder.clone()));
                    }))
            }))
            .child(
                Button::new("projects-browse")
                    .primary()
                    .control_labelled(Lucide::FolderOpen, "Open folder…")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ProjectPickerEvent::Browse))),
            )
            .children(close)
    }

    fn row(&self, index: usize, listed: &Listed, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let folder = &listed.folder;
        let name = folder_name(folder);
        let hover = theme.list_hover;
        let picked = folder.clone();
        let note = if listed.missing {
            Some("Not available")
        } else {
            (self.current.as_ref() == Some(folder)).then_some("This session")
        };
        h_flex()
            .id(SharedString::from(format!("project-{}", folder.display())))
            .test_support()
            .aria_label(SharedString::from(format!("Project {name}")))
            .flex_none()
            .gap_3()
            .px_2()
            .py_1p5()
            .rounded(theme.radius)
            .when(index == self.marked, |this| this.bg(theme.list_active))
            .when(!listed.missing, |this| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(ProjectPickerEvent::Pick(picked.clone()));
                    }))
            })
            .child(Icon::new(Lucide::FolderOpen).text_color(theme.muted_foreground))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .when(listed.missing, |this| {
                        this.text_color(theme.muted_foreground)
                    })
                    .child(name)
                    .child(
                        div()
                            .truncate()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(folder.display().to_string()),
                    ),
            )
            .children(note.map(|note| {
                div()
                    .flex_none()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(note)
            }))
            .context_menu({
                let (page, folder) = (cx.entity().downgrade(), folder.clone());
                move |menu, _, _| menu.item(remove_item(page.clone(), folder.clone()))
            })
            .into_any_element()
    }

    fn rows(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let matching = self.matching(cx);
        let note = if self.folders.is_empty() {
            "Folders you work in are listed here."
        } else {
            "No folders match the search."
        };
        if matching.is_empty() {
            return vec![
                div()
                    .px_2()
                    .py_3()
                    .text_color(cx.theme().muted_foreground)
                    .child(note)
                    .into_any_element(),
            ];
        }
        let folders = matching.into_iter().enumerate();
        folders
            .map(|(index, listed)| self.row(index, listed, cx))
            .collect()
    }
}

fn remove_item(page: WeakEntity<ProjectPicker>, folder: PathBuf) -> PopupMenuItem {
    PopupMenuItem::new("Remove from list").on_click(move |_, _, cx| {
        let _ = page.update(cx, |this, cx| this.forget(&folder, cx));
    })
}

impl Render for ProjectPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id("projects")
            .test_support()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.mark(|marked| marked.saturating_sub(1), cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.mark(|marked| marked + 1, cx);
            }))
            .capture_action(cx.listener(Self::on_enter))
            .capture_action(cx.listener(Self::on_escape))
            .w(rems(WIDTH_REMS))
            .max_w_full()
            .max_h_full()
            .min_h_0()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .text_sm()
            .child(self.top_bar(cx))
            .child(
                div()
                    .id("projects-search")
                    .test_support()
                    .flex_none()
                    .px_2()
                    .pt_2()
                    .child(Input::new(&self.search)),
            )
            .child(
                v_flex()
                    .id("projects-rows")
                    .min_h_0()
                    .p_2()
                    .gap_0p5()
                    .overflow_y_scroll()
                    .children(self.rows(cx)),
            )
    }
}
