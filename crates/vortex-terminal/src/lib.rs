//! A shell on a pseudoterminal, and the screen it draws, for the terminal
//! panel. The emulation is `alacritty_terminal`'s; the panel sees only the
//! types here.

mod find;
mod integration;
mod job;
mod keys;
mod mouse;
mod screen;
mod sight;

use std::{
    borrow::Cow,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg},
    grid::{Dimensions, Scroll},
    index::{Column, Point, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{Config, Term, TermMode, viewport_to_point},
    tty,
    vte::ansi::{Processor, StdSyncHandler},
};
use async_channel::{Receiver, Sender};

use integration::Integration;

pub use find::{Found, Link, Stretch};
pub use keys::{Key, Modifiers, encode, parse_key};
pub use mouse::{Button, Mouse, MouseAction};
pub use screen::{Cursor, CursorShape, Decoration, Ink, Screen, Span, Style};
pub use sight::{Position, Scroller};

/// The grid in cells, and a cell in pixels, which some programs ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: u16,
    pub lines: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Size {
    fn window(self) -> WindowSize {
        WindowSize {
            num_lines: self.lines,
            num_cols: self.columns,
            cell_width: self.cell_width,
            cell_height: self.cell_height,
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.lines.max(1))
    }

    fn columns(&self) -> usize {
        usize::from(self.columns.max(1))
    }
}

/// A cell on the screen, as the panel sees it: counted from the top line in
/// sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub line: usize,
    pub column: usize,
    /// Whether it is in the right half of the cell.
    pub right: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// The screen changed.
    Changed,
    /// The title the shell gave; `None` goes back to none.
    Title(Option<String>),
    /// Text a program asked to put on the clipboard.
    Copy(String),
    /// The shell runs this line now, empty when it does not say which. Only
    /// shells Vortex knows tell.
    Ran(String),
    /// The shell waits at its prompt in `folder` again; `code` is what the
    /// last command ended with.
    Ended { code: i32, folder: PathBuf },
    /// The shell ended.
    Exited,
}

#[derive(Clone)]
struct Listener {
    events: Sender<TerminalEvent>,
    /// Answers the emulator writes back; set once the loop exists, which
    /// needs the emulator first.
    pty: Arc<OnceLock<EventLoopSender>>,
    /// How many times output arrived.
    output: Arc<AtomicU64>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        if matches!(event, Event::Wakeup) {
            self.output.fetch_add(1, Ordering::Relaxed);
        }
        let sent = match event {
            Event::Wakeup | Event::MouseCursorDirty | Event::CursorBlinkingChange => {
                TerminalEvent::Changed
            }
            Event::Title(title) => {
                integration::told(&title).unwrap_or(TerminalEvent::Title(Some(title)))
            }
            Event::ResetTitle => TerminalEvent::Title(None),
            Event::ClipboardStore(_, text) => TerminalEvent::Copy(text),
            Event::Exit => TerminalEvent::Exited,
            Event::PtyWrite(text) => {
                if let Some(pty) = self.pty.get() {
                    let _ = pty.send(Msg::Input(Cow::Owned(text.into_bytes())));
                }
                return;
            }
            // Comes before the last output is read; `Exit` comes after it.
            Event::ChildExit(_)
            | Event::Bell
            | Event::ClipboardLoad(..)
            | Event::ColorRequest(..)
            | Event::TextAreaSizeRequest(_) => return,
        };
        let _ = self.events.try_send(sent);
    }
}

/// What a shell starts with.
#[derive(Clone, Copy, Default)]
pub struct Start<'a> {
    /// Where files that shells read at their start may be kept; without it,
    /// some do not tell what they run.
    pub scripts: Option<&'a Path>,
    /// Shown above its first line, such as what an earlier one showed.
    pub above: Option<&'a str>,
}

/// The user's shell in a folder. Dropping it ends the shell.
pub struct Terminal {
    term: Arc<FairMutex<Term<Listener>>>,
    pty: EventLoopSender,
    size: Size,
    output: Arc<AtomicU64>,
    /// The process id the pty started, to tell whether a shell runs
    /// something.
    shell: u32,
    /// Whether that process is macOS's `login`, which starts the shell as
    /// its child and leaves it in a group of its own.
    wrapped: bool,
    scroller: Scroller,
}

impl Terminal {
    /// Starts the user's login shell in `folder`; what it does arrives on
    /// the receiver.
    pub fn spawn(
        folder: &Path,
        size: Size,
        start: Start<'_>,
    ) -> anyhow::Result<(Self, Receiver<TerminalEvent>)> {
        let known = std::env::var("SHELL").ok().filter(|_| cfg!(unix));
        let told = known.map(|shell| integration::of(&shell, start.scripts));
        let mut told = told.unwrap_or_default();
        told.shell = told.shell.or_else(job::default_shell);
        Self::spawn_shell(told, folder, size, start.above)
    }

    fn spawn_shell(
        Integration { env, shell }: Integration,
        folder: &Path,
        size: Size,
        above: Option<&str>,
    ) -> anyhow::Result<(Self, Receiver<TerminalEvent>)> {
        let (events, received) = async_channel::unbounded();
        let slot = Arc::new(OnceLock::new());
        let output = Arc::new(AtomicU64::new(0));
        let listener = Listener {
            events,
            pty: slot.clone(),
            output: output.clone(),
        };
        let mut term = Term::new(Config::default(), &size, listener.clone());
        if let Some(above) = above {
            Processor::<StdSyncHandler>::new().advance(&mut term, above.as_bytes());
        }
        let term = Arc::new(FairMutex::new(term));
        let options = tty::Options {
            shell,
            working_directory: Some(folder.to_owned()),
            env: environment(env),
            ..tty::Options::default()
        };
        let pty = tty::new(&options, size.window(), 0)?;
        let shell = job::shell_pid(&pty);
        let wrapped = cfg!(target_os = "macos") && options.shell.is_none();
        // Without draining, what a program prints right before it ends is lost
        // when the loop hears of the end first.
        let drain_on_exit = true;
        let event_loop = EventLoop::new(term.clone(), listener, pty, drain_on_exit, false)?;
        let pty = event_loop.channel();
        let _ = slot.set(pty.clone());
        // The loop's thread ends with the shell or with `Msg::Shutdown`.
        drop(event_loop.spawn());
        Ok((
            Self {
                scroller: Scroller::new(term.clone()),
                term,
                pty,
                size,
                output,
                shell,
                wrapped,
            },
            received,
        ))
    }

    /// Types `bytes`, which brings the newest output back into sight.
    pub fn write(&self, bytes: Vec<u8>) {
        let mut term = self.term.lock();
        term.selection = None;
        term.scroll_display(Scroll::Bottom);
        self.scroller.left_at(&term);
        drop(term);
        let _ = self.pty.send(Msg::Input(Cow::Owned(bytes)));
    }

    /// Types `text` as pasted, so the shell does not run it line by line
    /// when it can tell.
    pub fn paste(&self, text: &str) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.write(pasted(text, bracketed));
    }

    /// The bytes the key `spec` names sends now, such as `ctrl+c` or
    /// `enter`; `None` when it names no key the terminal takes.
    #[must_use]
    pub fn key_named(&self, spec: &str) -> Option<Vec<u8>> {
        let (name, modifiers) = parse_key(spec)?;
        let typed = if name == "space" { " " } else { name.as_str() };
        let key = Key {
            name: &name,
            text: (typed.chars().count() == 1).then_some(typed),
            modifiers,
        };
        self.key(&key)
    }

    /// The bytes `key` sends now, if any.
    #[must_use]
    pub fn key(&self, key: &Key<'_>) -> Option<Vec<u8>> {
        let app_cursor = self.term.lock().mode().contains(TermMode::APP_CURSOR);
        encode(key, app_cursor)
    }

    pub fn resize(&mut self, size: Size) {
        if size == self.size {
            return;
        }
        self.size = size;
        let _ = self.pty.send(Msg::Resize(size.window()));
        self.term.lock().resize(size);
    }

    /// Scrolls the history up by `lines`, or down when negative. Full-screen
    /// programs get arrow keys instead, as other terminals send them.
    pub fn scroll(&self, lines: i32) {
        let mut term = self.term.lock();
        let alternate = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;
        if !term.mode().contains(alternate) {
            term.scroll_display(Scroll::Delta(lines));
            self.scroller.left_at(&term);
            return;
        }
        let app_cursor = term.mode().contains(TermMode::APP_CURSOR);
        drop(term);
        let arrow = if lines > 0 { "up" } else { "down" };
        let key = Key::named(arrow);
        let bytes = encode(&key, app_cursor).unwrap_or_default();
        let times = usize::try_from(lines.unsigned_abs()).unwrap_or(0);
        let _ = self.pty.send(Msg::Input(Cow::Owned(bytes.repeat(times))));
    }

    /// Starts selecting at `spot`; `words` selects whole words, as a double
    /// click does.
    pub fn select_from(&self, spot: Spot, words: bool) {
        let mut term = self.term.lock();
        let (point, side) = point(&term, spot);
        let kind = if words {
            SelectionType::Semantic
        } else {
            SelectionType::Simple
        };
        term.selection = Some(Selection::new(kind, point, side));
    }

    pub fn select_to(&self, spot: Spot) {
        let mut term = self.term.lock();
        let (point, side) = point(&term, spot);
        if let Some(selection) = term.selection.as_mut() {
            selection.update(point, side);
        }
    }

    /// The selected text; `None` when nothing is selected.
    #[must_use]
    pub fn selection(&self) -> Option<String> {
        let text = self.term.lock().selection_to_string()?;
        (!text.is_empty()).then_some(text)
    }

    /// What is in sight now.
    #[must_use]
    pub fn screen(&self) -> Screen {
        screen::read(&self.term.lock())
    }

    /// The last `lines` lines, scrollback included, as plain text.
    #[must_use]
    pub fn text(&self, lines: usize) -> String {
        screen::text(&self.term.lock(), lines)
    }

    /// Whether a program other than the shell runs in the foreground, so
    /// that closing the terminal would end it.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        job::is_busy(self.shell, self.wrapped)
    }

    /// How many times output arrived; it stops changing when the program
    /// goes quiet.
    #[must_use]
    pub fn output(&self) -> u64 {
        self.output.load(Ordering::Relaxed)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.pty.send(Msg::Shutdown);
    }
}

/// What programs look at to tell what this terminal can draw, and what the
/// shell itself takes from `own`.
fn environment(own: Vec<(String, String)>) -> HashMap<String, String> {
    let ours = [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "vortex"),
    ];
    let ours = ours.map(|(key, value)| (key.to_owned(), value.to_owned()));
    ours.into_iter().chain(own).collect()
}

fn pasted(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        // An escape inside would end the paste early and run the rest.
        let text = text.replace('\x1b', "");
        return format!("\x1b[200~{text}\x1b[201~").into_bytes();
    }
    text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
}

fn point<T>(term: &Term<T>, spot: Spot) -> (Point, Side) {
    let offset = term.grid().display_offset();
    let last_line = term.screen_lines().saturating_sub(1);
    let last_column = term.columns().saturating_sub(1);
    let seen = Point::new(
        spot.line.min(last_line),
        Column(spot.column.min(last_column)),
    );
    let side = if spot.right { Side::Right } else { Side::Left };
    (viewport_to_point(offset, seen), side)
}

#[cfg(test)]
mod tests;
