//! The MCP servers button in the composer strip and the panel it opens:
//! each server with how it stands, a switch for it and a way to try it
//! again. The button is colored while one the user wants does not work, and
//! hidden where there are none.

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, Context, Hsla, SharedString, TestSupportExt, WeakEntity,
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        popover::Popover,
        switch::Switch,
        v_flex,
    },
    div, px,
};
use vortex_agent::{McpChange, McpServer, McpStatus, SessionCommand};

use super::{ChatView, StripPanel};
use crate::scale::{ScaledButton as _, ScaledText as _};

const PANEL_WIDTH: f32 = 380.;
const LIST_MAX_HEIGHT: f32 = 360.;

impl ChatView {
    pub(super) fn mcp_button(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let servers: Vec<McpServer> = self.agent.mcp().cloned().collect();
        if servers.is_empty() {
            return None;
        }
        let trouble = servers.iter().filter(|it| it.status.is_trouble());
        let trouble: Vec<String> = trouble
            .map(|it| format!("{} {}", it.name, short(it)))
            .collect();
        let tooltip = match trouble.as_slice() {
            [] => "MCP servers".to_owned(),
            trouble => format!("MCP servers: {}", trouble.join(", ")),
        };
        let trigger = Button::new("chat-mcp")
            .ghost()
            .control_icon(Lucide::Cable)
            .accessibility_label(tooltip.clone())
            .when(!trouble.is_empty(), |button| {
                button.text_color(cx.theme().warning)
            })
            .tooltip(tooltip);
        let (view, changing) = (cx.entity().downgrade(), self.mcp_changing.clone());
        let opener = view.clone();
        Some(
            Popover::new("chat-mcp-popover")
                .anchor(Anchor::BottomLeft)
                .trigger(trigger)
                .open(self.is_open(StripPanel::Mcp))
                .on_open_change(move |open, _, cx| {
                    let _ = opener.update(cx, |view, cx| view.set_mcp_open(*open, cx));
                })
                .content(move |_, _, cx| panel(&servers, changing.as_deref(), &view, cx)),
        )
    }

    /// Opens or closes the panel; opening asks for the servers as they stand
    /// now, with their tools.
    fn set_mcp_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.show_panel(StripPanel::Mcp, open) {
            self.send_command(SessionCommand::RefreshMcp);
        }
        cx.notify();
    }

    fn change_mcp(&mut self, name: &str, change: McpChange, cx: &mut Context<Self>) {
        let command = SessionCommand::ChangeMcp {
            name: name.to_owned(),
            change,
        };
        if self.send_command(command) {
            self.mcp_changing = Some(name.to_owned());
        }
        cx.notify();
    }
}

fn panel(
    servers: &[McpServer],
    changing: Option<&str>,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let rows = servers.iter().map(|server| row(server, changing, view, cx));
    v_flex()
        .id("chat-mcp-panel")
        .test_support()
        .w(px(PANEL_WIDTH))
        .gap_1()
        .text_sm()
        .child("MCP servers")
        .child(
            v_flex()
                .id("chat-mcp-list")
                .max_h(px(LIST_MAX_HEIGHT))
                .overflow_y_scroll()
                .gap_1()
                .children(rows),
        )
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child("A server turned off stays off in this project."),
        )
}

fn row(
    server: &McpServer,
    changing: Option<&str>,
    view: &WeakEntity<ChatView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let this_changing = changing == Some(server.name.as_str());
    let said = if this_changing {
        "Changing…".to_owned()
    } else {
        long(server)
    };
    let id = |part: &str| SharedString::from(format!("mcp-{part}-{}", server.name));
    let act = |change: fn(bool) -> McpChange| {
        let (view, name) = (view.clone(), server.name.clone());
        move |on: bool, cx: &mut App| {
            let _ = view.update(cx, |view, cx| view.change_mcp(&name, change(on), cx));
        }
    };
    let (turn, again) = (act(McpChange::Turn), act(|_| McpChange::Reconnect));
    h_flex()
        .id(id("server"))
        .test_support()
        .aria_label(SharedString::from(format!("{}: {said}", server.name)))
        .gap_2()
        .px_1()
        .py_0p5()
        .child(dot(server.status, cx))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(server.name.clone()))
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(said),
                ),
        )
        .when(server.status.is_trouble(), |row| {
            row.child(
                Button::new(id("again"))
                    .outline()
                    .small()
                    .flex_none()
                    .label("Try again")
                    .disabled(changing.is_some())
                    .on_click(move |_, _, cx| again(true, cx)),
            )
        })
        .child(
            Switch::new(id("switch"))
                .checked(server.status != McpStatus::Off)
                .disabled(changing.is_some())
                .on_click(move |on, _, cx| turn(*on, cx)),
        )
}

fn dot(status: McpStatus, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let color: Hsla = match status {
        McpStatus::Connected => theme.success,
        McpStatus::Failed => theme.danger,
        McpStatus::NeedsSignIn => theme.warning,
        McpStatus::Pending | McpStatus::Off => theme.muted_foreground,
    };
    div().flex_none().size(px(8.)).rounded_full().bg(color)
}

fn short(server: &McpServer) -> &'static str {
    match server.status {
        McpStatus::NeedsSignIn => "needs you to sign in",
        _ => "did not start",
    }
}

fn long(server: &McpServer) -> String {
    let stands = match server.status {
        McpStatus::Connected => match server.tools.len() {
            0 => "Connected".to_owned(),
            1 => "1 tool".to_owned(),
            count => format!("{count} tools"),
        },
        McpStatus::Pending => "Starting…".to_owned(),
        McpStatus::Off => "Off".to_owned(),
        McpStatus::NeedsSignIn => {
            return "Needs you to sign in: run claude in a terminal, then /mcp".to_owned();
        }
        McpStatus::Failed => {
            return match &server.error {
                Some(error) => format!("Did not start: {error}"),
                None => "Did not start".to_owned(),
            };
        }
    };
    match set_up(&server.scope) {
        "" => stands,
        place => format!("{stands} · {place}"),
    }
}

/// Where a server was set up, by what Claude Code calls the place.
fn set_up(scope: &str) -> &str {
    match scope {
        "user" => "set up by you",
        "local" => "set up by you, for this project",
        "project" => "from the project's .mcp.json",
        "dynamic" => "given as the session started",
        "claudeai" => "from claude.ai",
        "managed" | "enterprise" => "from your organization",
        scope => scope,
    }
}
