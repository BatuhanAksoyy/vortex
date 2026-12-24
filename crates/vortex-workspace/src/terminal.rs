//! The terminals beside the chats: shells in the session's folder, in tabs,
//! in the place the browser takes when that is open. The user opens some,
//! the chat's agent others.

mod agent;
mod contrast;
mod grid;
mod input;
mod moving;
mod split;
mod tab_menu;
mod tabs;

use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, EventEmitter, FocusHandle, Focusable, SharedString, Task, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{ActiveTheme, Icon, Sizable as _, h_flex, v_flex},
    div,
};
use vortex_terminal::{Size, Terminal, TerminalEvent};

pub use input::bind_keys;
pub use tabs::{TerminalTabs, TerminalTabsEvent};

const KEY_CONTEXT: &str = "Terminal";

/// The shell ended, as `exit` ends it.
pub struct ShellExited;

enum State {
    Running(Terminal),
    Failed(String),
    Exited,
}

// An interactive shell stays alive after login. Send the result as an
// OSC title, consumed once by the tab that ran the command.
const FAILURE: &str = "vortex-command-failed";
const SUCCESS: &str = "vortex-command-succeeded";

fn tracked_command(command: &str) -> String {
    if cfg!(windows) {
        format!(
            "{command}; if ($? -and $LASTEXITCODE -eq 0) {{ [Console]::Write(\"$([char]27)]2;{SUCCESS}$([char]7)\") }} else {{ [Console]::Write(\"$([char]27)]2;{FAILURE}$([char]7)\") }}"
        )
    } else {
        format!("{command} && printf '\\033]2;{SUCCESS}\\007' || printf '\\033]2;{FAILURE}\\007'")
    }
}

pub struct TerminalPanel {
    finished: Option<async_channel::Sender<()>>,
    state: State,
    /// What the tab is called by, to the user and to the agent.
    number: u32,
    /// The harness that opened it, such as `Claude Code`; `None` for the
    /// user's own.
    opener: Option<&'static str>,
    /// The command the agent ran in it last.
    command: Option<String>,
    /// What the shell calls itself, as it sets the window title.
    title: Option<String>,
    focus: FocusHandle,
    grid: grid::Grid,
    /// Whether the mouse is held over the screen, selecting.
    selecting: bool,
    /// The cell the program was last told the mouse moved to, so it hears
    /// of each cell once rather than of every pixel.
    pointed: Option<(usize, usize)>,
    /// Scrolling not yet a whole line, in pixels.
    scrolled: f32,
    _events: Task<()>,
}

impl EventEmitter<ShellExited> for TerminalPanel {}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalPanel {
    /// The user's shell in `folder`; without one, the panel runs none.
    fn new(
        folder: Option<&Path>,
        number: u32,
        opener: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let grid = grid::Grid::measure(window, cx);
        // The size is a guess until the panel is laid out.
        let size = Size {
            columns: 80,
            lines: 24,
            cell_width: grid.cell_pixels().0,
            cell_height: grid.cell_pixels().1,
        };
        let spawned = folder.map(|folder| Terminal::spawn(folder, size));
        let (state, events) = match spawned {
            Some(Ok((terminal, events))) => {
                (State::Running(terminal), Self::follow(events, window, cx))
            }
            None => (
                State::Failed("No shell runs here.".to_owned()),
                Task::ready(()),
            ),
            Some(Err(error)) => (
                State::Failed(format!("The shell did not start: {error:#}")),
                Task::ready(()),
            ),
        };
        Self {
            state,
            number,
            opener,
            command: None,
            finished: None,
            title: None,
            focus: cx.focus_handle(),
            grid,
            selecting: false,
            pointed: None,
            scrolled: 0.,
            _events: events,
        }
    }

    fn follow(
        events: async_channel::Receiver<TerminalEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = next_event(&events).await
                && this.update(cx, |this, cx| this.on_event(event, cx)).is_ok()
            {}
        })
    }

    fn on_event(&mut self, event: TerminalEvent, cx: &mut Context<Self>) {
        match event {
            TerminalEvent::Changed => {}
            TerminalEvent::Title(Some(title))
                if self.finished.is_some() && matches!(title.as_str(), SUCCESS | FAILURE) =>
            {
                if let Some(done) = self.finished.take()
                    && title == SUCCESS
                {
                    let _ = done.try_send(());
                }
            }
            TerminalEvent::Title(title) => self.title = title,
            TerminalEvent::Copy(text) => {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            }
            TerminalEvent::Exited => {
                if matches!(self.state, State::Exited) {
                    return;
                }
                self.state = State::Exited;
                cx.emit(ShellExited);
            }
        }
        cx.notify();
    }

    fn terminal(&self) -> Option<&Terminal> {
        match &self.state {
            State::Running(terminal) => Some(terminal),
            State::Failed(_) | State::Exited => None,
        }
    }

    /// Whether its shell runs.
    pub fn running(&self) -> bool {
        self.terminal().is_some()
    }

    /// Whether a program runs in it besides the shell, which closing ends.
    pub fn is_busy(&self) -> bool {
        self.terminal().is_some_and(Terminal::is_busy)
    }

    pub fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    /// Calls the tab `number` from now on, in the terminals it moved to.
    fn renumber(&mut self, number: u32, cx: &mut Context<Self>) {
        self.number = number;
        cx.notify();
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    pub fn opener(&self) -> Option<&'static str> {
        self.opener
    }

    /// What its tab says: the agent's command, or what the shell calls
    /// itself.
    pub fn label(&self) -> SharedString {
        let label = self.command.as_ref().or(self.title.as_ref());
        label.map_or_else(|| "Terminal".into(), |label| label.clone().into())
    }

    /// The shell, or why there is none.
    fn shell(&self) -> Result<&Terminal, String> {
        match &self.state {
            State::Running(terminal) => Ok(terminal),
            State::Failed(message) => Err(message.clone()),
            State::Exited => Err("The shell ended.".to_owned()),
        }
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let screen = match &self.state {
            State::Running(terminal) => terminal.screen(),
            State::Failed(message) => return notice(message.clone(), cx),
            State::Exited => return notice("The shell ended.".to_owned(), cx),
        };
        let focused = self.focus.is_focused(window);
        self.grid.render(screen, focused, window, cx)
    }

    /// Who opened the terminal, over an agent's, so the user can tell it is
    /// not their own.
    fn opened_by(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let opener = self.opener?;
        let theme = cx.theme();
        let line = h_flex()
            .id("terminal-opener")
            .test_support()
            .flex_none()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(Icon::new(Lucide::Bot).small().text_color(theme.primary))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(format!("Opened by {opener}")),
            );
        Some(line)
    }
}

/// The next event, after the screen changes that came with it: output
/// comes in bursts, and one frame shows them all.
async fn next_event(events: &async_channel::Receiver<TerminalEvent>) -> Option<TerminalEvent> {
    let event = events.recv().await.ok()?;
    if event != TerminalEvent::Changed {
        return Some(event);
    }
    loop {
        match events.try_recv() {
            Ok(TerminalEvent::Changed) => {}
            Ok(other) => return Some(other),
            Err(_) => return Some(TerminalEvent::Changed),
        }
    }
}

fn notice(message: String, cx: &Context<TerminalPanel>) -> gpui_kit::AnyElement {
    v_flex()
        .id("terminal-notice")
        .size_full()
        .items_center()
        .justify_center()
        .p_6()
        .text_center()
        .text_color(cx.theme().muted_foreground)
        .child(message)
        .into_any_element()
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content(window, cx);
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .children(self.opened_by(cx))
            .child(self.screen_area(content, cx))
    }
}

#[cfg(test)]
mod tests;
