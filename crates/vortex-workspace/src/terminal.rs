//! The terminals beside the chats: shells in the session's folder, in tabs,
//! in the place the browser takes when that is open. The user opens some,
//! the chat's agent others.

mod agent;
mod asleep;
mod composing;
mod drawing;
mod finding;
mod grid;
mod input;
mod keeping;
mod linking;
mod moving;
mod own_font;
mod phone;
mod screen_menu;
mod scrolling;
mod split;
mod strip;
mod tab;
mod tab_menu;
mod tabs;
mod work;

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, EventEmitter, FocusHandle, Focusable, SharedString, Task, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{ActiveTheme, Icon, Sizable as _, h_flex, v_flex},
    div,
};
use vortex_chat::Quote;
use vortex_terminal::{Size, Start, Terminal, TerminalEvent};

use asleep::Before;
pub use input::bind_keys;
pub use keeping::KeptTerminals;
pub use own_font::OwnFont;
pub use tabs::{TerminalTabs, TerminalTabsEvent};
use work::Work;

const KEY_CONTEXT: &str = "Terminal";

/// What a terminal tells the tabs it is in.
pub enum TerminalPanelEvent {
    /// The shell ended, as `exit` ends it.
    ShellExited,
    /// The user went to it.
    Focused,
    /// What it runs, or its name, changed.
    WorkChanged,
    /// A file named on the screen, and its line from 0.
    OpenFile(PathBuf, Option<u32>),
    /// The page of a server on this computer.
    OpenPage(String),
    /// What is selected goes with the message being written.
    AddToMessage(Quote),
}

enum State {
    Running(Terminal),
    /// No shell yet: one starts once the user presses a key.
    Asleep(Option<Before>),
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

/// Where a terminal's shell starts.
#[derive(Clone, Default)]
pub struct Home {
    /// Without one, no shell runs.
    pub folder: Option<PathBuf>,
    /// Where files that shells read at their start may be kept.
    pub scripts: Option<PathBuf>,
}

impl Home {
    fn at(&self, folder: Option<&Path>) -> Self {
        let folder = self.folder.as_deref().map(|own| folder.unwrap_or(own));
        Self {
            folder: folder.map(Path::to_path_buf),
            scripts: self.scripts.clone(),
        }
    }
}

pub struct TerminalPanel {
    finished: Option<async_channel::Sender<()>>,
    state: State,
    home: Home,
    /// What the tab is called by, to the user and to the agent.
    number: u32,
    /// The harness that opened it, such as `Claude Code`; `None` for the
    /// user's own.
    opener: Option<&'static str>,
    work: Work,
    focus: FocusHandle,
    grid: grid::Grid,
    /// Whether the mouse is held over the screen, selecting.
    selecting: bool,
    /// The cell the program was last told the mouse moved to, so it hears
    /// of each cell once rather than of every pixel.
    pointed: Option<(usize, usize)>,
    /// Scrolling not yet a whole line, in pixels.
    scrolled: f32,
    /// What the input method composes, not typed yet.
    composing: SharedString,
    finding: Option<finding::Finding>,
    /// What the mouse is over that opens.
    link: Option<linking::Leads>,
    events: Task<()>,
}

impl EventEmitter<TerminalPanelEvent> for TerminalPanel {}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalPanel {
    /// A terminal at `home` with no shell yet, which [`Self::start`] runs.
    fn new(
        home: Home,
        number: u32,
        opener: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, |_, _, cx| {
            cx.emit(TerminalPanelEvent::Focused);
        })
        .detach();
        Self {
            state: State::Asleep(None),
            home,
            number,
            opener,
            work: Work::default(),
            finished: None,
            focus,
            grid: grid::Grid::measure(window, cx),
            selecting: false,
            pointed: None,
            scrolled: 0.,
            composing: SharedString::default(),
            finding: None,
            link: None,
            events: Task::ready(()),
        }
    }

    /// Runs the user's shell, under what an earlier one showed.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let State::Asleep(before) = &self.state else {
            return;
        };
        let above = before.as_ref().map(Before::above);
        // The size is a guess until the panel is laid out.
        let size = Size {
            columns: 80,
            lines: 24,
            cell_width: self.grid.cell_pixels().0,
            cell_height: self.grid.cell_pixels().1,
        };
        let start = Start {
            scripts: self.home.scripts.as_deref(),
            above: above.as_deref(),
        };
        let folder = self.home.folder.as_deref();
        self.state = match folder.map(|folder| Terminal::spawn(folder, size, start)) {
            Some(Ok((terminal, events))) => {
                self.events = Self::follow(events, window, cx);
                State::Running(terminal)
            }
            None => State::Failed("No shell runs here.".to_owned()),
            Some(Err(error)) => State::Failed(format!("The shell did not start: {error:#}")),
        };
        cx.emit(TerminalPanelEvent::WorkChanged);
        cx.notify();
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
            TerminalEvent::Changed => self.find_again(cx),
            TerminalEvent::Title(title) => self.titled(title),
            TerminalEvent::Copy(text) => {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            }
            TerminalEvent::Ran(line) => {
                self.work.ran(line);
                cx.emit(TerminalPanelEvent::WorkChanged);
            }
            TerminalEvent::Ended { code, folder } => {
                self.work.ended(code);
                self.home.folder = Some(folder);
                cx.emit(TerminalPanelEvent::WorkChanged);
            }
            TerminalEvent::Exited if matches!(self.state, State::Exited) => return,
            TerminalEvent::Exited => {
                self.state = State::Exited;
                cx.emit(TerminalPanelEvent::ShellExited);
            }
        }
        cx.notify();
    }

    fn titled(&mut self, title: Option<String>) {
        let result = title
            .as_deref()
            .filter(|it| [SUCCESS, FAILURE].contains(it));
        let Some((result, done)) = result.zip(self.finished.as_ref()) else {
            return self.work.titled(title);
        };
        if result == SUCCESS {
            let _ = done.try_send(());
        }
        self.finished = None;
    }

    fn terminal(&self) -> Option<&Terminal> {
        match &self.state {
            State::Running(terminal) => Some(terminal),
            _ => None,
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

    /// What its tab says.
    pub fn label(&self) -> SharedString {
        self.work.label(self.opener.is_some()).into()
    }

    /// The shell, or why there is none.
    fn shell(&self) -> Result<&Terminal, String> {
        match &self.state {
            State::Running(terminal) => Ok(terminal),
            State::Asleep(_) => Err("No shell runs in it now.".to_owned()),
            State::Failed(message) => Err(message.clone()),
            State::Exited => Err("The shell ended.".to_owned()),
        }
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let (screen, found) = match &self.state {
            State::Running(terminal) => (terminal.screen(), self.found_in_sight(terminal)),
            State::Asleep(before) => return self.render_asleep(before.as_ref(), cx),
            State::Failed(message) => return notice(message.clone(), cx),
            State::Exited => return notice("The shell ended.".to_owned(), cx),
        };
        let shown = grid::Shown {
            screen,
            found,
            link: self.link.as_ref().map(linking::Leads::cells),
            focused: self.focus.is_focused(window),
            composing: self.composing.clone(),
        };
        self.grid.render(shown, window, cx)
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
            .relative()
            .bg(theme.background)
            .children(self.opened_by(cx))
            .children(self.render_finding(cx))
            .child(self.screen_area(content, cx))
            .children(self.render_new_lines(cx))
    }
}

#[cfg(test)]
mod tests;
