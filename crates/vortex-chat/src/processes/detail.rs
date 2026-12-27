//! The picked process beside the table: everything known about it, its
//! whole command line, and stopping it.

use std::{path::Path, time::SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, SharedString, TestSupportExt,
    component::{
        ActiveTheme, IconName,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, rems,
};

use super::{
    ProcessesDialog,
    cells::stop_button,
    rows::{Row, cpu, duration, memory},
};
use crate::scale::{ScaledButton as _, ScaledText as _};

const DETAIL_REMS: f32 = 22.0;
const LABEL_REMS: f32 = 7.0;

/// The details of process `pid`, given its row while it still runs.
pub(super) fn render(
    pid: u32,
    row: Option<Row>,
    all: bool,
    cx: &Context<ProcessesDialog>,
) -> AnyElement {
    let theme = cx.theme();
    let pane = v_flex()
        .id("process-detail")
        .test_support()
        .flex_none()
        .w(rems(DETAIL_REMS))
        .h_full()
        .overflow_y_scroll()
        .p_3()
        .gap_3()
        .border_l_1()
        .border_color(theme.border);
    let close = close_button(cx);
    let Some(row) = row else {
        let text = format!("Process {pid} has ended.");
        return pane
            .aria_label(SharedString::from(text.clone()))
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_1()
                            .text_color(theme.muted_foreground)
                            .child(text),
                    )
                    .child(close),
            )
            .into_any_element();
    };
    let process = row.process;
    let name = program(&process.command, process.exe.as_deref());
    let action = if row.is_agent() {
        div()
            .text_caption()
            .text_color(theme.muted_foreground)
            .child("This is the session's agent. Close its tab to stop it.")
            .into_any_element()
    } else {
        stop_button("process-detail-stop", pid).into_any_element()
    };
    pane.aria_label(SharedString::from(name.clone()))
        .child(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(name),
                )
                .child(close),
        )
        .child(facts(row, all, cx))
        .child(command(&process.command, cx))
        .child(h_flex().child(action))
        .into_any_element()
}

fn close_button(cx: &Context<ProcessesDialog>) -> Button {
    Button::new("process-detail-close")
        .ghost()
        .row_icon(IconName::Close)
        .tooltip("Close details")
        .on_click(cx.listener(|page, _, _, cx| page.close_details(cx)))
}

fn facts(row: Row, all: bool, cx: &App) -> impl IntoElement {
    let process = row.process;
    let now = SystemTime::now();
    let running = now
        .duration_since(process.started_at)
        .map_or_else(|_| "—".to_owned(), duration);
    let path =
        |path: Option<&Path>| path.map_or_else(|| "—".to_owned(), |p| p.display().to_string());
    v_flex()
        .gap_1()
        .when(all, |this| {
            this.child(fact("Session", row.chat.to_string(), cx))
        })
        .child(fact("PID", process.pid.to_string(), cx))
        .child(fact(
            "Parent",
            process
                .parent
                .map_or_else(|| "—".to_owned(), |pid| pid.to_string()),
            cx,
        ))
        .child(fact("Status", process.status.clone(), cx))
        .child(fact("Started", started(process.started_at), cx))
        .child(fact("Running for", running, cx))
        .child(fact("CPU", cpu(process.cpu), cx))
        .child(fact("Memory", memory(process.memory), cx))
        .child(fact("Directory", path(process.cwd.as_deref()), cx))
        .child(fact("Executable", path(process.exe.as_deref()), cx))
}

fn fact(name: &'static str, value: String, cx: &App) -> impl IntoElement {
    h_flex()
        .id(SharedString::from(format!(
            "process-fact-{}",
            name.to_lowercase().replace(' ', "-")
        )))
        .test_support()
        .aria_label(SharedString::from(value.clone()))
        .items_start()
        .gap_2()
        .child(
            div()
                .flex_none()
                .w(rems(LABEL_REMS))
                .text_color(cx.theme().muted_foreground)
                .child(name),
        )
        .child(div().min_w_0().flex_1().overflow_hidden().child(value))
}

fn command(text: &str, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .gap_1()
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child("Command line"),
        )
        .child(
            div()
                .id("process-command")
                .test_support()
                .aria_label(SharedString::from(text.to_owned()))
                .p_2()
                .rounded(theme.radius)
                .bg(theme.secondary)
                .overflow_hidden()
                .text_caption()
                .font_family(theme.mono_font_family.clone())
                .child(text.to_owned()),
        )
}

/// The program's name: the command's first word, without its directory.
/// A program file whose path has spaces, as under `C:Program Files`, is
/// that path rather than its first word, and Windows' `.exe` is left off,
/// so `node` reads the same on every system.
pub(super) fn program(command: &str, exe: Option<&Path>) -> String {
    let first = exe
        .map(|exe| exe.to_string_lossy())
        .filter(|exe| command.starts_with(exe.as_ref()))
        .map_or_else(
            || {
                command
                    .split_whitespace()
                    .next()
                    .unwrap_or(command)
                    .to_owned()
            },
            std::borrow::Cow::into_owned,
        );
    let path = Path::new(&first);
    let exe = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let name = if exe {
        path.file_stem()
    } else {
        path.file_name()
    };
    name.map_or(first.clone(), |name| name.to_string_lossy().into_owned())
}

/// "2026-11-24 14:05:09", local time.
fn started(at: SystemTime) -> String {
    jiff::Timestamp::try_from(at).map_or_else(
        |_| "—".to_owned(),
        |at| {
            at.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_named_without_its_directory() {
        assert_eq!(
            program("/usr/local/bin/node server.js --port 3000", None),
            "node"
        );
        assert_eq!(program("sleep 30", None), "sleep");
        assert_eq!(program("", None), "");
        let node = Path::new("/opt/my tools/node.exe");
        assert_eq!(
            program("/opt/my tools/node.exe server.js", Some(node)),
            "node"
        );
        assert_eq!(program("PING.EXE -n 3", None), "PING");
    }
}
