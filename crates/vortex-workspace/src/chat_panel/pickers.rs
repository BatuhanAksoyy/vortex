//! What a chat shows over itself to pick from: the project to work in and
//! the conversation to go on with.

use std::path::PathBuf;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, FocusHandle, Focusable as _, KeyDownEvent, Window, component::input::Escape,
    div,
};

use super::{ChatPanel, ChatPanelEvent};
use crate::{
    conversation_picker::{ConversationPicker, ConversationPickerEvent},
    project_picker::{ProjectPicker, ProjectPickerEvent},
};

impl ChatPanel {
    /// Shows `folders` over the chat, to pick the one to work in.
    pub fn open_projects(
        &mut self,
        folders: Vec<PathBuf>,
        default: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.project.read(cx).root().to_owned();
        let page = cx.new(|cx| {
            ProjectPicker::new(folders, Some(current), window, cx).offering_default(default)
        });
        let subscription = cx.subscribe_in(&page, window, |this, _, event, window, cx| {
            if let ProjectPickerEvent::Forget(folder) = event {
                cx.emit(ChatPanelEvent::ForgetProject(folder.clone()));
                return;
            }
            this.close_projects(window, cx);
            match event {
                ProjectPickerEvent::Pick(folder) if folder != this.project.read(cx).root() => {
                    cx.emit(ChatPanelEvent::OpenProject(folder.clone()));
                }
                ProjectPickerEvent::Browse => cx.emit(ChatPanelEvent::BrowseProjects),
                ProjectPickerEvent::Pick(_)
                | ProjectPickerEvent::Forget(_)
                | ProjectPickerEvent::Close => {}
            }
        });
        window.focus(&page.read(cx).focus_handle(cx), cx);
        self.projects = Some((page, subscription));
        cx.notify();
    }

    /// Where the keyboard goes in the panel: to the page over the chat, if
    /// one is open.
    pub(super) fn keyboard(&self, cx: &App) -> FocusHandle {
        if let Some((page, _)) = &self.projects {
            page.read(cx).focus_handle(cx)
        } else if let Some((page, _)) = &self.picker {
            page.read(cx).focus_handle()
        } else if let Some((review, _)) = &self.review {
            review.read(cx).focus_handle()
        } else {
            self.chat.read(cx).focus_handle(cx)
        }
    }

    /// Escape pressed in the chat under a page is the page's, and stops no
    /// turn.
    pub(super) fn leave_page(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some((page, _)) = &self.projects {
            page.update(cx, |page, cx| page.back(window, cx));
        } else if let Some((page, _)) = &self.picker {
            page.update(cx, |_, cx| cx.emit(ConversationPickerEvent::Close));
        } else if let Some((review, _)) = &self.review {
            review.update(cx, |review, cx| review.back(window, cx));
        } else {
            return false;
        }
        true
    }

    fn close_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.projects.take().is_some() {
            self.chat.read(cx).focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.chat.read(cx).session_id().map(str::to_owned);
        let sessions = self.project.read(cx).sessions().clone();
        let project = self.project.read(cx).root().to_path_buf();
        let backends = self.chat.read(cx).backends().cloned();
        let picker = cx.new(|cx| {
            ConversationPicker::new(sessions, current, window, cx).with_worktrees_of(
                &project,
                backends.as_ref(),
                cx,
            )
        });
        let subscription = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
            this.close_picker(window, cx);
            if let ConversationPickerEvent::Pick { session, worktree } = event {
                cx.emit(ChatPanelEvent::Open {
                    session: session.clone(),
                    worktree: worktree.clone(),
                });
            }
        });
        window.focus(&picker.read(cx).focus_handle(), cx);
        self.picker = Some((picker, subscription));
        cx.notify();
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.take().is_some() {
            self.chat.read(cx).focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    /// Holds the chat, under what opens over it.
    pub(super) fn under_pages(cx: &Context<Self>) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.leave_page(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.leave_page(window, cx) {
                    cx.stop_propagation();
                }
            }))
    }
}
